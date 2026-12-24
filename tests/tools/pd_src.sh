#!/bin/sh
# tests/tools/pd_src.sh: print the path of the extracted Pd 0.56-5 source, the pure-data commit
# ci/Dockerfile pins (PD_COMMIT / PD_SHA256), downloading it only when the cache is missing.
#
#   sh tests/tools/pd_src.sh            prints e.g. /.../pdlang-cache/pure-data-f009fd8d
#
# Cache: $PDLANG_PD_SRC when set; else, in the CI image, the tree it ships ($PDLANG_LIBPD_SRC/pure-data, the same commit,
# printed as is when complete); else pure-data-f009fd8d beside the hvcc reference store $PDLANG_REFCACHE_DIR. One of the
# three must be set; the cache is outside git. The tarball's sha256 is checked before extraction. A failed or mismatched
# download leaves no cache: the tarball is fetched and extracted in a temp dir in the cache's parent, and only a complete
# tree is renamed into place.
# Plain POSIX sh; progress and errors go to stderr, the path alone to stdout. Cite files as src/<file>.c at f009fd8d.
set -eu

PD_COMMIT=f009fd8d7b537e209e09898d487fdf1bf547da2b
PD_SHA256=29ad07f1f13dd199e2ebcd3c486dca4c496e4874dd856c925dc3891e11e58267
PD_URL="https://github.com/pure-data/pure-data/archive/${PD_COMMIT}.tar.gz"

# A complete cache holds the header and a source file the docs cite.
complete() {
    [ -f "$1/src/m_pd.h" ] && [ -f "$1/src/d_array.c" ]
}

if [ -z "${PDLANG_PD_SRC:-}" ] && [ -n "${PDLANG_LIBPD_SRC:-}" ] && complete "$PDLANG_LIBPD_SRC/pure-data"; then
    printf '%s\n' "$PDLANG_LIBPD_SRC/pure-data"
    exit 0
fi

if [ -n "${PDLANG_PD_SRC:-}" ]; then
    dest=$PDLANG_PD_SRC
elif [ -n "${PDLANG_REFCACHE_DIR:-}" ]; then
    dest=$(dirname "$PDLANG_REFCACHE_DIR")/pure-data-f009fd8d
else
    echo "pd_src.sh: set PDLANG_PD_SRC (the Pd source cache) or PDLANG_REFCACHE_DIR (the hvcc reference store it sits beside)" >&2
    exit 2
fi

if complete "$dest"; then
    printf '%s\n' "$dest"
    exit 0
fi
if [ -e "$dest" ]; then
    echo "pd_src.sh: $dest exists but is not a complete Pd source tree; remove it and re-run" >&2
    exit 1
fi

parent=$(dirname "$dest")
mkdir -p "$parent"
tmp=$(mktemp -d "$parent/.pd_src.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

echo "pd_src.sh: downloading $PD_URL" >&2
curl -sSfL -o "$tmp/pd.tar.gz" "$PD_URL"
if ! echo "${PD_SHA256}  $tmp/pd.tar.gz" | sha256sum -c - >/dev/null 2>&1; then
    echo "pd_src.sh: sha256 mismatch for $PD_URL (want $PD_SHA256, got $(sha256sum "$tmp/pd.tar.gz" | cut -d' ' -f1))" >&2
    exit 1
fi
tar -xzf "$tmp/pd.tar.gz" -C "$tmp"
if ! complete "$tmp/pure-data-$PD_COMMIT"; then
    echo "pd_src.sh: the tarball has no pure-data-$PD_COMMIT/src/m_pd.h and src/d_array.c" >&2
    exit 1
fi
# Another run may have filled the cache meanwhile: keep its copy.
if ! complete "$dest"; then
    mv "$tmp/pure-data-$PD_COMMIT" "$dest"
fi
complete "$dest"
printf '%s\n' "$dest"
