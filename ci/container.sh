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
#     target dir and builds), each at the same absolute path as on the host
#   * the hvcc oracle checkout $PDLANG_HVCC_SRC (read-only)
#   * the FascinationMachine corpus $PDLANG_FM_SRC (read-only; `ci/run.sh fm` and the FascinationMachine
#     legs; skipped with a note when unset or absent)
#   * the OWL patch library $PDLANG_PLIB_SRC (read-only; `ci/run.sh plib` and the library legs; skipped
#     with a note when unset or absent)
#   * the OwlProgram checkout $PDLANG_OWLPROG_SRC (read-only; its Tools/hvcc is the hvcc fork the `owl`
#     mode's reference runs, harness/owl/fork_ref.sh; skipped with a note when unset or absent)
#   * the hvcc reference store $PDLANG_REFCACHE_DIR (read-write; created when missing; not mounted
#     with PDLANG_REFCACHE=off). The container also gets PDLANG_IMAGE_ID (this image's ID) for the cache key.
# These five inputs are mounted at fixed in-container paths (C_HVCC, C_FM, C_PLIB, C_OWLPROG, C_REFCACHE
# below), which the harness assumes; the env vars say where they are on the host and have no default:
# PDLANG_HVCC_SRC is required, PDLANG_REFCACHE_DIR is required unless PDLANG_REFCACHE=off, and an unset
# PDLANG_FM_SRC / PDLANG_PLIB_SRC / PDLANG_OWLPROG_SRC is not mounted (with the note above).
# The container runs as the HOST uid:gid, with HOME inside scratch, so nothing in
# the tree or scratch becomes root-owned.
#
# Env knobs: PDLANG_IMAGE (tag, default pdlang-ci:c32), PDLANG_HVCC_SRC, PDLANG_FM_SRC, PDLANG_PLIB_SRC,
# PDLANG_OWLPROG_SRC,
# SCRATCH_DIR (required: this session's scratch dir; ci/run.sh's host entry defaults it),
# PDLANG_REFCACHE (on|off|verify, default on) and PDLANG_REFCACHE_DIR (see above),
# CARGO_TARGET_DIR (passed in when set; `run` defaults it to $SCRATCH_DIR/pdlang_cargo_target),
# SIGEXPR_PD_AUDIO and CTLEXPR_PD_AUDIO (passed in when set: the audio list `ci/run.sh sigexpr-pd` /
# `ctlexpr-pd` reads in place of harness/baselines/<leg>-audio-<mode>.txt, for testing the check; the path must lie
# in the worktree or $SCRATCH_DIR, the container's read-write mounts),
# BENCH_WARMUP, BENCH_REPS, PDLANG_CTX_PARTITION, PDLANG_REFCACHE_STATS (passed in when set),
# PDLANG_COMMIT (not a knob: set in the container to the host's `git -C <worktree root> rev-parse HEAD`,
# unset when that fails; harness/owl/devtest/build.sh writes it to its manifest),
# PDLANG_CARGO_JOBS (N in the $SCRATCH_DIR/cargo_home/config.toml `[build] jobs = N` written when that
# file is missing, default 4; an existing file is never changed), DOCKER (the docker command, default docker).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
IMAGE="${PDLANG_IMAGE:-pdlang-ci:c32}"
# Inside the container the inputs are always at these paths, which the harness assumes (and the image's
# HVCC_SRC build arg bakes in); on the host PDLANG_HVCC_SRC, PDLANG_FM_SRC, PDLANG_PLIB_SRC,
# PDLANG_OWLPROG_SRC and PDLANG_REFCACHE_DIR say where they are.
WS=/work/crew/workspace
C_HVCC="$WS/owl-hvcc-migration/upstream/hvcc"
C_FM="$WS/owl-patch-repos/FascinationMachine"
C_PLIB="$WS/owl-patch-repos/PatchLibrary"
C_OWLPROG="$WS/OwlProgram"
C_REFCACHE="$WS/pdlang-cache/hvcc-refs"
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
mkdir -p "$SCRATCH_DIR/home" "$SCRATCH_DIR/cargo_home"
# A default cap on cargo's parallel jobs, so several gate runs at once (up to 4 on a 16-core host) do not
# exhaust the machine. Written only when missing: an existing config.toml (e.g. hand-edited) is never
# changed. PDLANG_CARGO_JOBS sets N (default 4).
CARGO_CFG="$SCRATCH_DIR/cargo_home/config.toml"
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
  "$DOCKER" build --build-arg "HVCC_SRC=$C_HVCC" -t "$IMAGE" -f "$HERE/Dockerfile" "$HERE" >&2
  "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE"
}

ensure () {
  if ! "$DOCKER" image inspect "$IMAGE" >/dev/null 2>&1; then
    build >/dev/null
  fi
}

run () {
  ensure
  local tty=()
  [ -t 0 ] && [ -t 1 ] && tty=(-it)
  local envs=(-e "SCRATCH_DIR=$SCRATCH_DIR"
              -e "HOME=$SCRATCH_DIR/home"
              -e "CARGO_HOME=$SCRATCH_DIR/cargo_home"
              -e "PDLANG_IMAGE=$IMAGE" -e "PDLANG_HVCC_SRC=$C_HVCC")
  local v
  for v in CARGO_TARGET_DIR BENCH_WARMUP BENCH_REPS PDLANG_CTX_PARTITION PDLANG_REFCACHE_STATS \
           SIGEXPR_PD_AUDIO CTLEXPR_PD_AUDIO; do
    [ -n "${!v:-}" ] && envs+=(-e "$v=${!v}")
  done
  # The worktree's commit, read on the host: git inside the container cannot read a linked worktree's
  # metadata (it lies outside the mounts). Unset when the host's git cannot name it.
  local commit
  if commit="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null)" && [ -n "$commit" ]; then
    envs+=(-e "PDLANG_COMMIT=$commit")
  fi
  # The hvcc reference store, READ-WRITE, plus the image ID (part of every cache key).
  # PDLANG_REFCACHE=off mounts nothing. An unusable store is not an error: the harness behaves as
  # `off` with one warning line (harness/refcache.py).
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
  # The OwlProgram checkout, READ-ONLY (its Tools/hvcc fork and HeavySource files are read in place,
  # never copied into the tree); skipped with a note when PDLANG_OWLPROG_SRC is unset or absent
  # (harness/owl/fork_ref.sh then stops).
  local owlprog=()
  if [ -n "$OWLPROG_SRC" ] && [ -d "$OWLPROG_SRC" ]; then
    owlprog=(-v "$OWLPROG_SRC:$C_OWLPROG:ro")
    envs+=(-e "PDLANG_OWLPROG_SRC=$C_OWLPROG")
  else
    echo "ci/container.sh: note: OwlProgram checkout PDLANG_OWLPROG_SRC=${OWLPROG_SRC:-(unset)} absent, not mounted" >&2
  fi
  # Core dumps off in every container, so a driver that aborts leaves no core file in the worktree
  # (harness/test_pdcheck.py in `quick` fails on one).
  exec "$DOCKER" run --rm ${tty[@]+"${tty[@]}"} \
    --ulimit core=0 \
    --user "$(id -u):$(id -g)" \
    -v "$ROOT:$ROOT" \
    -v "$HVCC_SRC:$C_HVCC:ro" \
    ${fm[@]+"${fm[@]}"} \
    ${plib[@]+"${plib[@]}"} \
    ${owlprog[@]+"${owlprog[@]}"} \
    ${rc[@]+"${rc[@]}"} \
    -v "$SCRATCH_DIR:$SCRATCH_DIR" \
    -w "$PWD" \
    "${envs[@]}" \
    "$IMAGE" "$@"
}

case "${1:-}" in
  build)    build ;;
  image-id) "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE" ;;
  # `run` defaults CARGO_TARGET_DIR to the gates' target dir (ci/run.sh, ci/test.sh, ci/probe.sh), so
  # `ci/container.sh run cargo build --release` builds the binary the gates and docs name; a caller's own value
  # wins. `shell` keeps cargo's default ./target (the CONTRIBUTING.md / USER-GUIDE.md build steps).
  run)      shift; [ $# -gt 0 ] || { echo "usage: ci/container.sh run <cmd> [...]" >&2; exit 2; }
            : "${CARGO_TARGET_DIR:=$SCRATCH_DIR/pdlang_cargo_target}"; run "$@" ;;
  shell)    run bash ;;
  *) echo "usage: ci/container.sh {build|run <cmd>...|shell|image-id}" >&2; exit 2 ;;
esac
