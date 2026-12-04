#!/bin/sh
# The spike's measurements (docs/RESEARCH-wasm-compiler.md), run in the container after build.sh:
#
#   ci/container.sh run sh research/wasm-compiler/measure.sh NATIVE_PDLANG OUT_DIR [RUNS]
#
# For each patch and mode: the native compiler's `-c --target=wasm32` wall time (whole process, RUNS runs
# after one warm-up; median / min / max), the wasm-hosted compiler's in Node (run.cjs: RUNS timed compiles
# after 2 warm-ups on one instance), and `cmp` of the two objects. Then the module's sizes: raw, `gzip -9`
# and brotli quality 11 (Node's zlib, window 24). Each patch runs from a copy of its folder in OUT_DIR. The two
# fire patches in fire/ are hvcc's tests/pd/speed/test-00-fire.pd and test-01-fire.pd (also the suite's
# tests/patches/hvctl/hvctl-test-0{0,1}-fire.pd); they load no abstraction.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
: "${SCRATCH_DIR:?set SCRATCH_DIR}"
NATIVE=$1
OUT=$2
RUNS=${3:-10}
WOUT=$SCRATCH_DIR/wasmc/out
NODE=$(ls -d /opt/emsdk/node/*/bin/node | head -1)
mkdir -p "$OUT"
echo "node: $NODE $("$NODE" --version) (V8 $("$NODE" -p process.versions.v8))"

stats() { # a list of numbers on stdin -> "median=.. min=.. max=.."
  sort -n | awk '{a[NR]=$1} END {m=(NR%2)?a[(NR+1)/2]:(a[NR/2]+a[NR/2+1])/2; printf "median_ms=%.1f min_ms=%.1f max_ms=%.1f", m, a[1], a[NR]}'
}

for p in tests/patches/sigexpr/p141a_nan.pd research/wasm-compiler/patch100.pd \
         research/wasm-compiler/fire/test-00-fire.pd research/wasm-compiler/fire/test-01-fire.pd; do
  d=$OUT/$(basename "$(dirname "$p")")
  mkdir -p "$d"
  cp "$ROOT/$(dirname "$p")"/*.pd "$d/"
  q=$d/$(basename "$p")
  boxes=$(cat "$ROOT/$(dirname "$p")"/*.pd | grep -c '^#X \(obj\|msg\|floatatom\|symbolatom\)' || true)
  own=$(grep -c '^#X \(obj\|msg\|floatatom\|symbolatom\)' "$q" || true)
  for m in pdlang hvcc; do
    "$NATIVE" -c --target=wasm32 -fcompat=$m "$q" -o "$d/native-$m.o" 2>/dev/null
    i=0; : > "$d/native-$m.ms"
    while [ $i -lt "$RUNS" ]; do
      s=$(date +%s%N)
      "$NATIVE" -c --target=wasm32 -fcompat=$m "$q" -o "$d/native-$m.o" 2>/dev/null
      e=$(date +%s%N)
      echo $(( (e - s) / 1000 )) | awk '{printf "%.1f\n", $1/1000}' >> "$d/native-$m.ms"
      i=$((i + 1))
    done
    echo "native patch=$p mode=$m file_boxes=$own boxes_with_folder=$boxes runs=$RUNS $(stats < "$d/native-$m.ms")"
    rm -f "$d/wasm-$m.o"
    "$NODE" "$HERE/run.cjs" "$WOUT" "$q" --mode $m --runs "$RUNS" --warmup 2 --obj "$d/wasm-$m.o" \
      || echo "wasm patch=$p mode=$m FAILED"
    if [ ! -f "$d/wasm-$m.o" ]; then r=no-object; : > "$d/wasm-$m.o"
    elif cmp "$d/native-$m.o" "$d/wasm-$m.o" >/dev/null; then r=identical; else r=DIFFERENT; fi
    echo "cmp patch=$p mode=$m native_bytes=$(wc -c < "$d/native-$m.o") wasm_bytes=$(wc -c < "$d/wasm-$m.o") $r"
  done
done

for f in pdlang.wasm pdlang.js; do
  raw=$(wc -c < "$WOUT/$f")
  gz=$(gzip -9 -c "$WOUT/$f" | wc -c)
  br=$("$NODE" -e '
    const z = require("zlib"), b = require("fs").readFileSync(process.argv[1]);
    const o = z.brotliCompressSync(b, { params: { [z.constants.BROTLI_PARAM_QUALITY]: 11,
      [z.constants.BROTLI_PARAM_LGWIN]: 24, [z.constants.BROTLI_PARAM_SIZE_HINT]: b.length } });
    console.log(o.length);' "$WOUT/$f")
  echo "size file=$f raw=$raw gzip9=$gz brotli11=$br"
done
