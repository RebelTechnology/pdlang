#!/usr/bin/env bash
# pdlang build container driver.
#
#   ci/container.sh build            # build/tag the pinned image (ci/Dockerfile), print its ID
#   ci/container.sh run <cmd> [...]  # build if needed, then run <cmd> inside the image
#   ci/container.sh shell            # interactive shell inside the image
#   ci/container.sh image-id         # print the image ID (sha256) of the current tag
#
# Bind mounts:
#   * the repo / worktree root and $SCRATCH_DIR (both read-write; scratch holds the cargo home,
#     target dir and builds), each at the same absolute path as on the host, and also at its other spellings
#     through a symlink (its physical path, and that path under the symlinked prefix of $HOME or $PWD, e.g.
#     /home/u for /a/home/u: `spellings` below), so a path in either spelling works inside
#   * the persistent cargo build cache $PDLANG_CARGO_CACHE when set (read-write, at every spelling as above; its cargo_home
#     and target replace the scratch ones, see use_cache_target and cached_run below)
#   * the hvcc oracle checkout $PDLANG_HVCC_SRC (read-only)
#   * the FascinationMachine corpus $PDLANG_FM_SRC (read-only; `ci/run.sh fm` and the FascinationMachine
#     legs; skipped with a note when unset or absent)
#   * the OWL patch library $PDLANG_PLIB_SRC (read-only; `ci/run.sh plib` and the library legs; skipped
#     with a note when unset or absent)
#   * the OwlProgram checkout $PDLANG_OWLPROG_SRC (read-only; its maths sources build the inexact leg's
#     `-fmath=host` OWL map, tests/tools/inexact/build_owl_hostmath.sh; skipped with a note when unset or absent)
#   * the hvcc reference store $PDLANG_REFCACHE_DIR (read-write; created when missing; not mounted
#     with PDLANG_REFCACHE=off). The container also gets PDLANG_IMAGE_ID (this image's ID) for the cache key.
#   * the shared golden cache $PDLANG_GOLDEN_CACHE when set (read-write, at every spelling as above; created when missing;
#     tests/README.md "Golden cache"): the suite's goldens are symbolic links into it, which resolve alike on the
#     host and in the container. The container also gets PDLANG_GOLDEN_CACHE. Unset: not mounted, with a note.
#   * the externals library repos, each read-only and skipped with a note when unset or absent: the cyclone library
#     $PDLANG_CYCLONE_SRC (a checkout of the pdlang-cyclone repo, which `ci/run.sh cyclone-ext` checks against
#     ci/cyclone.pin and runs) and the ELSE library $PDLANG_ELSE_SRC (a checkout of the pdlang-else repo, which
#     `ci/run.sh else-ext` checks against ci/else.pin and runs)
#   * the benchmark scripts $PDLANG_BENCH_SRC (read-only; a pdlang-tools/bench checkout outside this repository, which `ci/run.sh bench`
#     runs; skipped with a note when unset or absent)
# These eight inputs are mounted at fixed in-container paths under /inputs, which name no host (C_HVCC, C_FM, C_PLIB,
# C_OWLPROG, C_REFCACHE, C_CYCLONE, C_ELSE, C_BENCH below); inside, each input's variable names its mount point, which
# is how the harness finds it. The env vars say where they are on the host and have no
# default: PDLANG_HVCC_SRC is required, PDLANG_REFCACHE_DIR is required unless PDLANG_REFCACHE=off, and an unset
# PDLANG_FM_SRC / PDLANG_PLIB_SRC / PDLANG_OWLPROG_SRC / PDLANG_CYCLONE_SRC / PDLANG_ELSE_SRC / PDLANG_BENCH_SRC is not
# mounted (with the note above).
# Any other host path is absent inside: `run` notes each argument of its command that names one (a bare absolute
# path, `--opt=/path` or `NAME=/path`) and runs the command anyway (note_unmounted_args).
# The container runs as the HOST uid:gid, with HOME inside scratch, so nothing in
# the tree or scratch becomes root-owned.
#
# Env knobs: PDLANG_IMAGE (tag, default pdlang-ci:c33), PDLANG_HVCC_SRC, PDLANG_FM_SRC, PDLANG_PLIB_SRC,
# PDLANG_OWLPROG_SRC, PDLANG_CYCLONE_SRC, PDLANG_ELSE_SRC, PDLANG_BENCH_SRC,
# SCRATCH_DIR (required: this session's scratch dir; ci/run.sh's host entry defaults it),
# PDLANG_REFCACHE (on|off|verify, default on) and PDLANG_REFCACHE_DIR (see above), PDLANG_GOLDEN_CACHE (see above;
# unset: no golden cache),
# CARGO_TARGET_DIR (passed in when set; `run` defaults it to $SCRATCH_DIR/pdlang_cargo_target, or with
# PDLANG_CARGO_CACHE to the cache's target; one under the worktree, $SCRATCH_DIR or the cache by its physical
# path only is re-spelt under that mount's spelling, with a note; one under none of them
# exits 2 before docker runs, naming the variable and the mounts), PDLANG_CARGO_CACHE (unset: no cache),
# BENCH_ARGS, PDLANG_CTX_PARTITION, PDLANG_REFCACHE_STATS, PDLANG_EXT_NO_PIN (passed in when set, any path
# in the worktree or $SCRATCH_DIR; the list is in `run` below),
# PDLANG_COMMIT (not a knob: set in the container to the host's `git -C <worktree root> rev-parse HEAD`,
# unset when that fails; the OWL device test kit's build script, kept outside this repository, writes it to its
# manifest, `pdlang --version` names it),
# PDLANG_COMMIT_DIRTY (not a knob: 1 when a tracked file of the worktree differs from that commit),
# PDLANG_CARGO_JOBS (N in the cargo home's config.toml `[build] jobs = N` written when that
# file is missing, default 4; an existing file is never changed), DOCKER (the docker command, default docker).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
IMAGE="${PDLANG_IMAGE:-pdlang-ci:c33}"
# Inside the container the inputs are always at these paths; `run` sets each input's variable to its mount point
# (the image finds the hvcc checkout through PDLANG_HVCC_SRC), and on the host PDLANG_HVCC_SRC, PDLANG_FM_SRC,
# PDLANG_PLIB_SRC, PDLANG_OWLPROG_SRC, PDLANG_REFCACHE_DIR, PDLANG_CYCLONE_SRC, PDLANG_ELSE_SRC and PDLANG_BENCH_SRC
# say where they are. /inputs does not exist in the image, so a mount there shadows nothing.
C_HVCC=/inputs/hvcc
C_FM=/inputs/FascinationMachine
C_PLIB=/inputs/PatchLibrary
C_OWLPROG=/inputs/OwlProgram
C_REFCACHE=/inputs/hvcc-refs
C_CYCLONE=/inputs/pdlang-cyclone
C_ELSE=/inputs/pdlang-else
C_BENCH=/inputs/pdlang-bench
: "${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}"
REFCACHE_MODE="${PDLANG_REFCACHE:-on}"
case "${1:-}" in
  run|shell)
    HVCC_SRC="${PDLANG_HVCC_SRC:?set PDLANG_HVCC_SRC (the host path of the hvcc checkout)}"
    case "$REFCACHE_MODE" in
      on|verify) REFCACHE_DIR="${PDLANG_REFCACHE_DIR:?set PDLANG_REFCACHE_DIR (the host path of the hvcc reference store), or PDLANG_REFCACHE=off}" ;;
    esac ;;
esac
FM_SRC="${PDLANG_FM_SRC:-}"
PLIB_SRC="${PDLANG_PLIB_SRC:-}"
OWLPROG_SRC="${PDLANG_OWLPROG_SRC:-}"
CYCLONE_SRC="${PDLANG_CYCLONE_SRC:-}"
ELSE_SRC="${PDLANG_ELSE_SRC:-}"
BENCH_SRC="${PDLANG_BENCH_SRC:-}"
# The persistent cargo build cache (PDLANG_CARGO_CACHE, an absolute host path, e.g. for a
# shared gate runner): when set, it is mounted read-write at each spelling of its path, the cargo home is
# $PDLANG_CARGO_CACHE/cargo_home and `run`'s default target dir is $PDLANG_CARGO_CACHE/target (see
# use_cache_target), so builds are incremental across sessions and worktrees. Unset: both in scratch.
CARGO_CACHE="${PDLANG_CARGO_CACHE:-}"
SCRATCH_TARGET="$SCRATCH_DIR/pdlang_cargo_target"
CARGO_HOME_DIR="$SCRATCH_DIR/cargo_home"
CACHE_TARGET=""  # the cache's target dir, once `run` builds into it
if [ -n "$CARGO_CACHE" ]; then
  case "$CARGO_CACHE" in
    /*) ;;
    *) echo "ci/container.sh: PDLANG_CARGO_CACHE must be an absolute path, not '$CARGO_CACHE'" >&2; exit 2 ;;
  esac
  mkdir -p "$CARGO_CACHE/target" "$CARGO_CACHE/cargo_home"
  CARGO_HOME_DIR="$CARGO_CACHE/cargo_home"
fi
mkdir -p "$SCRATCH_DIR/home" "$CARGO_HOME_DIR"
# A default cap on cargo's parallel jobs, so several gate runs at once (up to 4 on a 16-core host) do not
# exhaust the machine. Written only when missing: an existing config.toml (e.g. hand-edited) is never
# changed. PDLANG_CARGO_JOBS sets N (default 4).
CARGO_CFG="$CARGO_HOME_DIR/config.toml"
if [ ! -e "$CARGO_CFG" ]; then
  CARGO_JOBS="${PDLANG_CARGO_JOBS:-4}"
  case "$CARGO_JOBS" in
    ''|*[!0-9]*|0) echo "ci/container.sh: PDLANG_CARGO_JOBS must be a positive integer, not '$CARGO_JOBS'" >&2; exit 2 ;;
  esac
  printf '[build]\njobs = %s\n' "$CARGO_JOBS" > "$CARGO_CFG"
fi
DOCKER="${DOCKER:-docker}"

build () {
  # Build context = ci/ only (the Dockerfile downloads everything itself).
  "$DOCKER" build -t "$IMAGE" -f "$HERE/Dockerfile" "$HERE" >&2
  "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE"
}

ensure () {
  if ! "$DOCKER" image inspect "$IMAGE" >/dev/null 2>&1; then
    build >/dev/null
  fi
}

# A path as the container sees it: absolute (a relative one is relative to $PWD, the container's -w), `.`, `..`
# and repeated slashes folded lexically. No symlink is resolved: a bind mount exposes its literal host path only.
lexical_path () {
  local p="$1" part
  case "$p" in /*) ;; *) p="$PWD/$p" ;; esac
  local parts=() out=()
  IFS=/ read -ra parts <<< "$p"
  for part in ${parts[@]+"${parts[@]}"}; do
    case "$part" in
      ''|.) ;;
      ..) [ ${#out[@]} -gt 0 ] && out=("${out[@]:0:${#out[@]}-1}") ;;
      *) out+=("$part") ;;
    esac
  done
  [ ${#out[@]} -gt 0 ] || { echo /; return; }
  printf '/%s' "${out[@]}"
  echo
}

# Is path $1 the directory $2 or inside it (both lexical)?
path_under () {
  [ "$1" = "$2" ] && return 0
  case "$1" in "${2%/}"/*) return 0 ;; esac
  return 1
}

# The physical spelling of path $1: lexical_path's, with every symlink in its longest existing directory prefix
# resolved (`pwd -P`); the components past that prefix (not yet created) are kept as written.
physical_path () {
  local head tail=""
  head="$(lexical_path "$1")"
  while [ "$head" != / ] && [ ! -d "$head" ]; do
    tail="/${head##*/}$tail"
    head="${head%/*}"
    [ -n "$head" ] || head=/
  done
  head="$(cd "$head" && pwd -P)"
  [ "$head" = / ] && [ -n "$tail" ] && head=""
  printf '%s%s\n' "$head" "$tail"
}

# The symlinked prefixes the caller's paths are spelt through, as "<logical prefix>|<physical prefix>" lines: for
# $HOME and $PWD (both as the shell spells them, e.g. /home/u for /a/home/u), the two spellings with their common
# trailing components dropped (/home|/a/home). A path whose physical spelling lies under a physical prefix has
# a second spelling under the logical one.
alias_prefixes () {
  local v l p
  for v in "${HOME:-}" "$PWD"; do
    [ -n "$v" ] && [ -d "$v" ] || continue
    l="$(lexical_path "$v")"
    p="$(physical_path "$v")"
    while [ "$l" != "$p" ] && [ "${l##*/}" = "${p##*/}" ] && [ "${l%/*}" != "" ] && [ "${p%/*}" != "" ]; do
      l="${l%/*}"
      p="${p%/*}"
    done
    [ "$l" != "$p" ] && echo "$l|$p"
  done
  return 0
}

# Every spelling of directory $1 the container mounts it under, one per line, each once: $1 as given (lexical),
# its physical path, and that path re-spelt under each logical prefix of alias_prefixes it lies under. So a path
# written in either spelling (a script's, an argument's) names the same directory inside the container.
spellings () {
  local given phys pair l p s seen=""
  given="$(lexical_path "$1")"
  phys="$(physical_path "$1")"
  for s in "$given" "$phys"; do
    case "$seen" in *"|$s|"*) ;; *) seen="$seen|$s|"; echo "$s" ;; esac
  done
  while IFS= read -r pair; do
    [ -n "$pair" ] || continue
    l="${pair%%|*}"
    p="${pair#*|}"
    path_under "$phys" "$p" || continue
    s="$l${phys#"$p"}"
    case "$seen" in *"|$s|"*) ;; *) seen="$seen|$s|"; echo "$s" ;; esac
  done <<< "$(alias_prefixes)"
}

# A CARGO_TARGET_DIR the container cannot write where the host sees it fails inside as a bare cargo error (or
# builds into the container's throwaway filesystem): refuse it before docker runs, naming the variable and the
# read-write mounts it must lie under. One that lies under a mount by its physical path only (spelt through a
# symlink the other way, /a/home/... for a /home/... SCRATCH_DIR) is re-spelt under that mount's own spelling,
# with a note, so a hand run and the gates (10km's `gate` sets SCRATCH_DIR) build into one target by one path.
check_target_dir () {
  [ -n "${CARGO_TARGET_DIR:-}" ] || return 0
  local t root scratch cache="" pt m pm
  t="$(lexical_path "$CARGO_TARGET_DIR")"
  root="$(lexical_path "$ROOT")"
  scratch="$(lexical_path "$SCRATCH_DIR")"
  [ -n "$CARGO_CACHE" ] && cache="$(lexical_path "$CARGO_CACHE")"
  if path_under "$t" "$root" || path_under "$t" "$scratch" || { [ -n "$cache" ] && path_under "$t" "$cache"; }; then
    return 0
  fi
  pt="$(physical_path "$t")"
  for m in "$root" "$scratch" ${cache:+"$cache"}; do
    pm="$(physical_path "$m")"
    if path_under "$pt" "$pm"; then
      echo "ci/container.sh: note: CARGO_TARGET_DIR=$CARGO_TARGET_DIR is $m${pt#"$pm"} by the mount's spelling; building there" >&2
      CARGO_TARGET_DIR="$m${pt#"$pm"}"
      return 0
    fi
  done
  echo "ci/container.sh: CARGO_TARGET_DIR=$CARGO_TARGET_DIR is under neither of the container's read-write mounts," \
       "the worktree $root and SCRATCH_DIR $scratch${cache:+ (nor the cargo cache PDLANG_CARGO_CACHE $cache)}:" \
       "cargo cannot build there; set it under one of them (e.g. \$SCRATCH_DIR/t_<worktree name>), or unset it" >&2
  exit 2
}

# A note per argument of the command that names a path the container does not have, run anyway: an absolute path
# given bare, as an option's value (`--out=/path`, `-o=/path`) or as a variable's (`env NAME=/path cmd`) that lies
# under none of the in-container mount points $MOUNTED (one per line, lexical) and outside the image's own system
# directories. Such a path is an empty or missing directory inside (an evidence dir, a host `/tmp` file, a host
# input's own path rather than its C_* mount point), which otherwise fails silently.
note_unmounted_args () {
  local a p m seen
  for a in "$@"; do
    case "$a" in
      /*) p="$a" ;;
      -*=/*) p="${a#*=}" ;;
      [A-Za-z_]*=/*) case "${a%%=*}" in *[!A-Za-z0-9_]*) continue ;; esac; p="${a#*=}" ;;
      *) continue ;;
    esac
    p="$(lexical_path "$p")"
    case "$p" in
      /usr|/usr/*|/opt|/opt/*|/bin|/bin/*|/sbin|/sbin/*|/lib|/lib/*|/lib32|/lib32/*|/lib64|/lib64/*|/etc|/etc/*|/dev|/dev/*|/proc|/proc/*|/sys|/sys/*) continue ;;
    esac
    seen=""
    while IFS= read -r m; do
      [ -n "$m" ] && path_under "$p" "$m" && { seen=1; break; }
    done <<< "$MOUNTED"
    [ -n "$seen" ] || echo "ci/container.sh: note: $a: not under a mounted path; the container does not see it" >&2
  done
  return 0
}

# The -v options that mount host directory $1 read-write at each of its spellings.
mount_spellings () {
  local s
  while IFS= read -r s; do
    [ -n "$s" ] && printf '%s\n' -v "$1:$s"
  done <<< "$(spellings "$1")"
}

run () {
  check_target_dir
  ensure
  local tty=()
  [ -t 0 ] && [ -t 1 ] && tty=(-it)
  local envs=(-e "SCRATCH_DIR=$SCRATCH_DIR"
              -e "HOME=$SCRATCH_DIR/home"
              -e "CARGO_HOME=$CARGO_HOME_DIR"
              -e "PDLANG_IMAGE=$IMAGE" -e "PDLANG_HVCC_SRC=$C_HVCC")
  local v
  # Variables passed in only when set (an unset or empty one is not forwarded). A forwarded path
  # must lie in the worktree or in $SCRATCH_DIR, the only host mounts that exist in the container: the evidence
  # dir is not mounted, and a host-only input (PDLANG_HVCC_SRC, PDLANG_FM_SRC, PDLANG_PLIB_SRC, PDLANG_OWLPROG_SRC,
  # PDLANG_REFCACHE_DIR, PDLANG_CYCLONE_SRC, PDLANG_BENCH_SRC) has its own mount point above and is not listed here. The probe dirs of the timed and ctlvec
  # legs are assigned without an override in `ci/run.sh`, so they are not listed.
  for v in CARGO_TARGET_DIR BENCH_ARGS PDLANG_CTX_PARTITION PDLANG_REFCACHE_STATS PDLANG_EXT_NO_PIN; do
    [ -n "${!v:-}" ] && envs+=(-e "$v=${!v}")
  done
  # The worktree's commit, read on the host: git inside the container cannot read a linked worktree's
  # metadata (it lies outside the mounts). Unset when the host's git cannot name it.
  local commit
  if commit="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null)" && [ -n "$commit" ]; then
    envs+=(-e "PDLANG_COMMIT=$commit")
    # A tracked file differs from that commit: `pdlang --version` says `dirty` (crates/pdlang-driver/build.rs).
    if [ -n "$(git -C "$ROOT" status --porcelain --untracked-files=no 2>/dev/null)" ]; then
      envs+=(-e "PDLANG_COMMIT_DIRTY=1")
    fi
  fi
  # The hvcc reference store, READ-WRITE, plus the image ID (part of every cache key).
  # PDLANG_REFCACHE=off mounts nothing. An unusable store is not an error: the harness behaves as
  # `off` with one warning line (tests/tools/refcache.py).
  local rc=()
  case "$REFCACHE_MODE" in
    off) envs+=(-e "PDLANG_REFCACHE=off") ;;
    on|verify)
      envs+=(-e "PDLANG_REFCACHE=$REFCACHE_MODE" -e "PDLANG_REFCACHE_DIR=$C_REFCACHE")
      if mkdir -p "$REFCACHE_DIR" 2>/dev/null && [ -w "$REFCACHE_DIR" ]; then
        rc=(-v "$REFCACHE_DIR:$C_REFCACHE")
        envs+=(-e "PDLANG_IMAGE_ID=$("$DOCKER" image inspect --format '{{.Id}}' "$IMAGE")")
      else
        echo "ci/container.sh: note: hvcc reference store $REFCACHE_DIR cannot be created / written, not mounted" >&2
      fi ;;
    *) echo "ci/container.sh: PDLANG_REFCACHE must be on|off|verify, not '$REFCACHE_MODE'" >&2; exit 2 ;;
  esac
  # The FascinationMachine corpus, READ-ONLY (used in place, never copied); skipped with a note
  # when PDLANG_FM_SRC is unset or the directory is absent.
  local fm=()
  if [ -n "$FM_SRC" ] && [ -d "$FM_SRC" ]; then
    fm=(-v "$FM_SRC:$C_FM:ro")
    envs+=(-e "PDLANG_FM_SRC=$C_FM")
  else
    echo "ci/container.sh: note: FascinationMachine corpus PDLANG_FM_SRC=${FM_SRC:-(unset)} absent, not mounted" >&2
  fi
  # The OWL patch library, READ-ONLY (used in place, never copied: its authors' licences are
  # unstated); skipped with a note when PDLANG_PLIB_SRC is unset or absent (`ci/run.sh plib` then stops).
  local plib=()
  if [ -n "$PLIB_SRC" ] && [ -d "$PLIB_SRC" ]; then
    plib=(-v "$PLIB_SRC:$C_PLIB:ro")
    envs+=(-e "PDLANG_PLIB_SRC=$C_PLIB")
  else
    echo "ci/container.sh: note: OWL patch library PDLANG_PLIB_SRC=${PLIB_SRC:-(unset)} absent, not mounted" >&2
  fi
  # The OwlProgram checkout, READ-ONLY (its files are read in place, never copied into the tree);
  # skipped with a note when PDLANG_OWLPROG_SRC is unset or absent (tests/tools/inexact/build_owl_hostmath.sh
  # then stops).
  local owlprog=()
  if [ -n "$OWLPROG_SRC" ] && [ -d "$OWLPROG_SRC" ]; then
    owlprog=(-v "$OWLPROG_SRC:$C_OWLPROG:ro")
    envs+=(-e "PDLANG_OWLPROG_SRC=$C_OWLPROG")
  else
    echo "ci/container.sh: note: OwlProgram checkout PDLANG_OWLPROG_SRC=${OWLPROG_SRC:-(unset)} absent, not mounted" >&2
  fi
  # The externals library repos, READ-ONLY (their Makefiles write only under their O= directory, in scratch);
  # each skipped with a note when its variable is unset or absent (its tier, `ci/run.sh cyclone-ext` /
  # `ci/run.sh else-ext`, then stops naming it). No other leg reads them.
  local cyclone=()
  if [ -n "$CYCLONE_SRC" ] && [ -d "$CYCLONE_SRC" ]; then
    cyclone=(-v "$CYCLONE_SRC:$C_CYCLONE:ro")
    envs+=(-e "PDLANG_CYCLONE_SRC=$C_CYCLONE")
  else
    echo "ci/container.sh: note: cyclone externals library PDLANG_CYCLONE_SRC=${CYCLONE_SRC:-(unset)} absent, not mounted" >&2
  fi
  local else_lib=()
  if [ -n "$ELSE_SRC" ] && [ -d "$ELSE_SRC" ]; then
    else_lib=(-v "$ELSE_SRC:$C_ELSE:ro")
    envs+=(-e "PDLANG_ELSE_SRC=$C_ELSE")
  else
    echo "ci/container.sh: note: ELSE externals library PDLANG_ELSE_SRC=${ELSE_SRC:-(unset)} absent, not mounted" >&2
  fi
  # The benchmark scripts, READ-ONLY (they write only under $SCRATCH_DIR); skipped with a note when
  # PDLANG_BENCH_SRC is unset or absent (`ci/run.sh bench` then stops naming it). No other leg reads it.
  local bench=()
  if [ -n "$BENCH_SRC" ] && [ -d "$BENCH_SRC" ]; then
    bench=(-v "$BENCH_SRC:$C_BENCH:ro")
    envs+=(-e "PDLANG_BENCH_SRC=$C_BENCH")
  else
    echo "ci/container.sh: note: benchmark scripts PDLANG_BENCH_SRC=${BENCH_SRC:-(unset)} absent, not mounted" >&2
  fi
  # The worktree, the scratch and the cargo cache, READ-WRITE, each at every spelling of its path (spellings): a
  # path written through the other side of a symlink (/a/home/... for /home/...) names the same directory inside.
  local root_mounts=() scratch_mounts=() cache=()
  mapfile -t root_mounts < <(mount_spellings "$ROOT")
  mapfile -t scratch_mounts < <(mount_spellings "$SCRATCH_DIR")
  [ -n "$CARGO_CACHE" ] && mapfile -t cache < <(mount_spellings "$CARGO_CACHE")
  # The shared golden cache, READ-WRITE at every spelling of its host path (an absolute path; created when missing):
  # a golden's symbolic link names it by the spelling of the run that made it.
  local gcache=()
  if [ -n "${PDLANG_GOLDEN_CACHE:-}" ]; then
    case "$PDLANG_GOLDEN_CACHE" in
      /*) ;;
      *) echo "ci/container.sh: PDLANG_GOLDEN_CACHE must be an absolute path, not '$PDLANG_GOLDEN_CACHE'" >&2; exit 2 ;;
    esac
    mkdir -p "$PDLANG_GOLDEN_CACHE"
    mapfile -t gcache < <(mount_spellings "$PDLANG_GOLDEN_CACHE")
    envs+=(-e "PDLANG_GOLDEN_CACHE=$PDLANG_GOLDEN_CACHE")
  else
    # Noted as the other unset inputs are: a detached run whose shell lacks it renders every golden again.
    echo "ci/container.sh: note: golden cache PDLANG_GOLDEN_CACHE unset, not mounted (a suite run renders every golden)" >&2
  fi
  # Core dumps off in every container, so a driver that aborts leaves no core file in the worktree
  # (tests/tools/test_pdcheck.py in `quick` fails on one).
  local cmd=("$DOCKER" run --rm ${tty[@]+"${tty[@]}"}
             --ulimit core=0
             --user "$(id -u):$(id -g)"
             "${root_mounts[@]}"
             -v "$HVCC_SRC:$C_HVCC:ro"
             ${fm[@]+"${fm[@]}"}
             ${plib[@]+"${plib[@]}"}
             ${owlprog[@]+"${owlprog[@]}"}
             ${cyclone[@]+"${cyclone[@]}"}
             ${else_lib[@]+"${else_lib[@]}"}
             ${bench[@]+"${bench[@]}"}
             ${rc[@]+"${rc[@]}"}
             ${cache[@]+"${cache[@]}"}
             ${gcache[@]+"${gcache[@]}"}
             "${scratch_mounts[@]}"
             -w "$PWD"
             "${envs[@]}"
             "$IMAGE" "$@")
  # The in-container mount points, read from the -v options above (HOST:CONTAINER[:ro]).
  local i MOUNTED="" vol
  for ((i = 0; i < ${#cmd[@]} - 1; i++)); do
    [ "${cmd[i]}" = -v ] || continue
    vol="${cmd[i + 1]#*:}"
    MOUNTED="$MOUNTED${vol%:ro}"$'\n'
  done
  note_unmounted_args "$@"
  if [ -z "$CACHE_TARGET" ] || [ ${#tty[@]} -gt 0 ]; then
    exec "${cmd[@]}"
  fi
  cached_run "${cmd[@]}"
}

# `run`'s default target dir with PDLANG_CARGO_CACHE set: the cache's target, for CARGO_TARGET_DIR unset
# or naming the scratch default (ci/test.sh and ci/probe.sh export that default). The scratch default
# path becomes a symlink to it, so whatever names $SCRATCH_DIR/pdlang_cargo_target/{debug,release}/pdlang
# finds the cache's build. A scratch default that is already a real directory (built before the cache was
# set) is kept, without the cache, with a note.
use_cache_target () {
  [ -n "$CARGO_CACHE" ] && [ "$CARGO_TARGET_DIR" = "$SCRATCH_TARGET" ] || return 0
  ln -s "$CARGO_CACHE/target" "$SCRATCH_TARGET" 2>/dev/null || true
  if [ -L "$SCRATCH_TARGET" ] && [ "$(readlink "$SCRATCH_TARGET")" = "$CARGO_CACHE/target" ]; then
    CACHE_TARGET="$CARGO_CACHE/target"
    CARGO_TARGET_DIR="$CACHE_TARGET"
  else
    echo "ci/container.sh: note: $SCRATCH_TARGET is not a link to $CARGO_CACHE/target, building there without the cache" >&2
  fi
}

# Build failures that a consistent target dir and cargo home never cause, only damaged files in them (a
# build killed mid-write, a truncated rlib / rmeta, an incremental session or registry download, a
# toolchain the cached crates were not built with). Each is an extended regex matched against the run's stderr.
CACHE_DAMAGE='error\[E0786\]|found invalid metadata files|error\[E0460\]|error\[E0514\]|error\[E0463\]: can.t find crate|error: incremental compilation|file format not recognized|file truncated|malformed archive|failed to verify the checksum|failed to unpack package'

# Run the docker command with the cache's target dir. Holds a shared flock on the cache (cargo's own lock
# serialises the builds themselves). When the run fails and its stderr shows cache damage
# (CACHE_DAMAGE), it takes the lock exclusively, clears the target dir and the cargo home (keeping
# config.toml) and runs the command once more, cold. The run's stderr passes through unchanged, stdout is
# not touched; a copy of stderr is kept in $SCRATCH_DIR/logs only when it showed damage.
cached_run () {
  local log rc st lock="$CARGO_CACHE/.lock"
  mkdir -p "$SCRATCH_DIR/logs"
  log="$SCRATCH_DIR/logs/container-cache-$(date -u +%Y%m%dT%H%M%S)-$$.stderr"
  local have_flock=""
  if command -v flock >/dev/null 2>&1; then
    have_flock=1
    exec 9>>"$lock"
    flock -s 9
  fi
  exec 3>&1
  set +e
  "$@" 2>&1 1>&3 3>&- | tee "$log" >&2
  st=("${PIPESTATUS[@]}")
  set -e
  rc=${st[0]}
  if [ "$rc" -ne 0 ] && grep -Eq "$CACHE_DAMAGE" "$log"; then
    echo "ci/container.sh: note: the build failed on damaged files in the cargo cache $CARGO_CACHE:" >&2
    grep -Em 3 "$CACHE_DAMAGE" "$log" | sed 's/^/ci\/container.sh:   /' >&2
    echo "ci/container.sh: note: clearing it and running once more from cold (stderr kept in $log)" >&2
    [ -n "$have_flock" ] && flock -x 9
    rm -rf "$CACHE_TARGET"
    find "$CARGO_CACHE/cargo_home" -mindepth 1 -maxdepth 1 ! -name config.toml -exec rm -rf {} +
    mkdir -p "$CACHE_TARGET"
    [ -n "$have_flock" ] && flock -s 9
    set +e
    "$@"
    rc=$?
    set -e
  else
    rm -f "$log"
  fi
  return "$rc"
}

case "${1:-}" in
  build)    build ;;
  image-id) "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE" ;;
  # `run` defaults CARGO_TARGET_DIR to the gates' target dir (ci/run.sh, ci/test.sh, ci/probe.sh), so
  # `ci/container.sh run cargo build --release` builds the binary the gates and docs name; a caller's own value
  # wins. `shell` keeps cargo's default ./target (the CONTRIBUTING.md / USER-GUIDE.md build steps).
  # With PDLANG_CARGO_CACHE set, the default is the cache's target instead (use_cache_target).
  run)      shift; [ $# -gt 0 ] || { echo "usage: ci/container.sh run <cmd> [...]" >&2; exit 2; }
            : "${CARGO_TARGET_DIR:=$SCRATCH_TARGET}"; check_target_dir; use_cache_target; run "$@" ;;
  shell)    run bash ;;
  *) echo "usage: ci/container.sh {build|run <cmd>...|shell|image-id}" >&2; exit 2 ;;
esac
