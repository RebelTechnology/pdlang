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
# The container runs as the HOST uid:gid, with HOME inside scratch, so nothing in
# the tree or scratch becomes root-owned.
#
# Env knobs: PDLANG_IMAGE (tag, default pdlang-ci:c30), PDLANG_HVCC_SRC,
# KIROCREW_SCRATCH (default /tmp/pdlang_ci_scratch, like ci/run.sh).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
IMAGE="${PDLANG_IMAGE:-pdlang-ci:c30}"
HVCC_SRC="${PDLANG_HVCC_SRC:-/work/crew/workspace/owl-hvcc-migration/upstream/hvcc}"
FM_SRC="${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}"
: "${KIROCREW_SCRATCH:=/tmp/pdlang_ci_scratch}"
mkdir -p "$KIROCREW_SCRATCH/home" "$KIROCREW_SCRATCH/cargo_home"
DOCKER="${DOCKER:-docker}"

build () {
  # Build context = ci/ only (the Dockerfile downloads everything itself).
  "$DOCKER" build --build-arg "HVCC_SRC=$HVCC_SRC" -t "$IMAGE" -f "$HERE/Dockerfile" "$HERE" >&2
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
              -e "PDLANG_IMAGE=$IMAGE")
  local v
  for v in CARGO_TARGET_DIR BENCH_WARMUP BENCH_REPS PDLANG_CTX_PARTITION; do
    [ -n "${!v:-}" ] && envs+=(-e "$v=${!v}")
  done
  # Cycle 65 (B-OP5 step 1): the FascinationMachine corpus, READ-ONLY, at the same absolute path (used in
  # place, never copied); skipped with a note when the directory is absent.
  local fm=()
  if [ -d "$FM_SRC" ]; then
    fm=(-v "$FM_SRC:$FM_SRC:ro")
    envs+=(-e "PDLANG_FM_SRC=$FM_SRC")
  else
    echo "ci/container.sh: note: FascinationMachine corpus $FM_SRC absent, not mounted" >&2
  fi
  exec "$DOCKER" run --rm ${tty[@]+"${tty[@]}"} \
    --user "$(id -u):$(id -g)" \
    -v "$ROOT:$ROOT" \
    -v "$HVCC_SRC:$HVCC_SRC:ro" \
    ${fm[@]+"${fm[@]}"} \
    -v "$KIROCREW_SCRATCH:$KIROCREW_SCRATCH" \
    -w "$PWD" \
    "${envs[@]}" \
    "$IMAGE" "$@"
}

case "${1:-}" in
  build)    build ;;
  image-id) "$DOCKER" image inspect --format '{{.Id}}' "$IMAGE" ;;
  run)      shift; [ $# -gt 0 ] || { echo "usage: ci/container.sh run <cmd> [...]" >&2; exit 2; }; run "$@" ;;
  shell)    run bash ;;
  *) echo "usage: ci/container.sh {build|run <cmd>...|shell|image-id}" >&2; exit 2 ;;
esac
