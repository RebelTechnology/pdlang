#!/usr/bin/env bash
# pdlang build container driver (cycle 29, BACKLOG B6 part 1).
#
#   ci/container.sh build            # build/tag the pinned image (ci/Dockerfile), print its ID
#   ci/container.sh run <cmd> [...]  # build if needed, then run <cmd> inside the image
#   ci/container.sh shell            # interactive shell inside the image
#   ci/container.sh image-id         # print the image ID (sha256) of the current tag
#
# Bind mounts (each at the SAME absolute path as on the host, so every path the
# harness/tests already use resolves unchanged):
#   * the repo / worktree root (read-write)
#   * the hvcc oracle checkout   $PDLANG_HVCC_SRC (read-only)
#   * $KIROCREW_SCRATCH          (read-write; cargo home, target dir, builds)
#   * the FascinationMachine corpus $PDLANG_FM_SRC (read-only; cycle 65, `ci/run.sh fm`;
#     skipped with a note when absent)
#   * the OWL patch library $PDLANG_PLIB_SRC (read-only; cycle 92, `ci/run.sh plib`; skipped with a note when
#     absent)
#   * the hvcc reference store $PDLANG_REFCACHE_DIR (read-write; cycle 89, BACKLOG B-OP1; default
#     /work/crew/workspace/pdlang-cache/hvcc-refs, created when missing; not mounted
#     with PDLANG_REFCACHE=off). The container also gets PDLANG_IMAGE_ID (this image's ID) for the cache key.
# The container runs as the HOST uid:gid, with HOME inside scratch, so nothing in
# the tree or scratch becomes root-owned.
#
# Env knobs: PDLANG_IMAGE (tag, default pdlang-ci:c31), PDLANG_HVCC_SRC,
# PDLANG_PLIB_SRC (cycle 92, the OWL patch library), KIROCREW_SCRATCH (default /tmp/pdlang_ci_scratch, like ci/run.sh),
# PDLANG_REFCACHE (on|off|verify, default on) and PDLANG_REFCACHE_DIR (cycle 89, see above),
# CARGO_TARGET_DIR (passed in when set; `run` defaults it to $KIROCREW_SCRATCH/pdlang_cargo_target, cycle 133),
# SIGEXPR_PD_AUDIO and CTLEXPR_PD_AUDIO (cycle 146; passed in when set: the audio list `ci/run.sh sigexpr-pd` /
# `ctlexpr-pd` reads in place of harness/baselines/<leg>-audio-<mode>.txt, for testing the check; the path must lie
# in the worktree or $KIROCREW_SCRATCH, the container's read-write mounts),
# PDLANG_CARGO_JOBS (cycle 163; N in the $KIROCREW_SCRATCH/cargo_home/config.toml `[build] jobs = N` written when that
# file is missing, default 4; an existing file is never changed).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
IMAGE="${PDLANG_IMAGE:-pdlang-ci:c31}"
# Inside the container the inputs are always at these paths, which the harness assumes; on the host
# PDLANG_HVCC_SRC, PDLANG_FM_SRC, PDLANG_PLIB_SRC and PDLANG_REFCACHE_DIR say where they are.
WS=/work/crew/workspace
C_HVCC="$WS/owl-hvcc-migration/upstream/hvcc"
C_FM="$WS/owl-patch-repos/FascinationMachine"
C_PLIB="$WS/owl-patch-repos/PatchLibrary"
C_REFCACHE="$WS/pdlang-cache/hvcc-refs"
HVCC_SRC="${PDLANG_HVCC_SRC:-$C_HVCC}"
FM_SRC="${PDLANG_FM_SRC:-$C_FM}"
PLIB_SRC="${PDLANG_PLIB_SRC:-$C_PLIB}"
REFCACHE_MODE="${PDLANG_REFCACHE:-on}"
REFCACHE_DIR="${PDLANG_REFCACHE_DIR:-$C_REFCACHE}"
: "${KIROCREW_SCRATCH:=${SCRATCH_DIR:-/tmp/pdlang_ci_scratch}}"
mkdir -p "$KIROCREW_SCRATCH/home" "$KIROCREW_SCRATCH/cargo_home"
# Cycle 163: a default cap on cargo's parallel jobs (16-core host, up to 4 engineers at once). Written only when
# missing: an existing config.toml (e.g. hand-edited) is never changed. PDLANG_CARGO_JOBS sets N (default 4).
CARGO_CFG="$KIROCREW_SCRATCH/cargo_home/config.toml"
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
  local envs=(-e "KIROCREW_SCRATCH=$KIROCREW_SCRATCH"
              -e "HOME=$KIROCREW_SCRATCH/home"
              -e "CARGO_HOME=$KIROCREW_SCRATCH/cargo_home"
              -e "PDLANG_IMAGE=$IMAGE" -e "PDLANG_HVCC_SRC=$C_HVCC")
  local v
  for v in CARGO_TARGET_DIR BENCH_WARMUP BENCH_REPS PDLANG_CTX_PARTITION PDLANG_REFCACHE_STATS \
           SIGEXPR_PD_AUDIO CTLEXPR_PD_AUDIO; do
    [ -n "${!v:-}" ] && envs+=(-e "$v=${!v}")
  done
  # Cycle 89 (B-OP1 step 1): the hvcc reference store, READ-WRITE at the same absolute path, plus the
  # image ID (part of every cache key). PDLANG_REFCACHE=off mounts nothing. An unusable store is not an
  # error: the harness behaves as `off` with one warning line (harness/refcache.py).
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
  # Cycle 65 (B-OP5 step 1): the FascinationMachine corpus, READ-ONLY, at the same absolute path (used in
  # place, never copied); skipped with a note when the directory is absent.
  local fm=()
  if [ -d "$FM_SRC" ]; then
    fm=(-v "$FM_SRC:$C_FM:ro")
    envs+=(-e "PDLANG_FM_SRC=$C_FM")
  else
    echo "ci/container.sh: note: FascinationMachine corpus $FM_SRC absent, not mounted" >&2
  fi
  # Cycle 92 (B-OP7 step 1): the OWL patch library, READ-ONLY, at the same absolute path (used in place, never
  # copied: its authors' licences are unstated); skipped with a note when absent (`ci/run.sh plib` then stops).
  local plib=()
  if [ -d "$PLIB_SRC" ]; then
    plib=(-v "$PLIB_SRC:$C_PLIB:ro")
    envs+=(-e "PDLANG_PLIB_SRC=$C_PLIB")
  else
    echo "ci/container.sh: note: OWL patch library $PLIB_SRC absent, not mounted" >&2
  fi
  # Cycle 144: core dumps off in every container, so a driver that aborts leaves no core file in the worktree
  # (harness/test_pdcheck.py in `quick` fails on one).
  exec "$DOCKER" run --rm ${tty[@]+"${tty[@]}"} \
    --ulimit core=0 \
    --user "$(id -u):$(id -g)" \
    -v "$ROOT:$ROOT" \
    -v "$HVCC_SRC:$C_HVCC:ro" \
    ${fm[@]+"${fm[@]}"} \
    ${plib[@]+"${plib[@]}"} \
    ${rc[@]+"${rc[@]}"} \
    -v "$KIROCREW_SCRATCH:$KIROCREW_SCRATCH" \
    -w "$PWD" \
    "${envs[@]}" \
    "$IMAGE" "$@"
}

case "${1:-}" in
  build)    build ;;
  image-id) "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE" ;;
  # Cycle 133: `run` defaults CARGO_TARGET_DIR to the gates' target dir (ci/run.sh, ci/test.sh, ci/probe.sh), so
  # `ci/container.sh run cargo build --release` builds the binary the gates and docs name; a caller's own value
  # wins. `shell` keeps cargo's default ./target (the CONTRIBUTING.md / USER-GUIDE.md build steps).
  run)      shift; [ $# -gt 0 ] || { echo "usage: ci/container.sh run <cmd> [...]" >&2; exit 2; }
            : "${CARGO_TARGET_DIR:=$KIROCREW_SCRATCH/pdlang_cargo_target}"; run "$@" ;;
  shell)    run bash ;;
  *) echo "usage: ci/container.sh {build|run <cmd>...|shell|image-id}" >&2; exit 2 ;;
esac
