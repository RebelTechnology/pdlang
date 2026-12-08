#!/bin/sh
# tests/tools/test_irpipe.sh: the IR normaliser of tests/tools/irpipe.sh (`--norm`), on the committed modules of
# harness/testdata/irpipe/ (no build, no LLVM; ci/run.sh quick runs it):
#   preds_a.ll / preds_b.ll  one function, the same but for the order of a loop header's predecessors (its
#       `; preds` comment and both phis, each phi with two forward references, so the renumbering alone would
#       name them in the other order) and of an exit block's two predecessors: equal once normalised, and equal to
#       preds.n.ll, the normalised text pinned
#   value_b.ll               preds_b.ll with one phi operand's constant changed: differs from preds_a.ll
# then the usage error of `--norm` without a file.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
IRP="$HERE/irpipe.sh"
T="$ROOT/harness/testdata/irpipe"
W=$(mktemp -d) || exit 1
trap 'rm -rf "$W"' EXIT
fails=0
bad () { echo "test_irpipe: FAIL: $*"; fails=$((fails + 1)); }
for f in preds_a preds_b value_b; do
  sh "$IRP" --norm "$T/$f.ll" > "$W/$f.n.ll" || bad "--norm $f.ll exited $?"
done
cmp -s "$T/preds_a.ll" "$T/preds_b.ll" && bad "preds_a.ll and preds_b.ll are the same file"
diff "$W/preds_a.n.ll" "$W/preds_b.n.ll" > "$W/ab.diff" || bad "preds_a / preds_b differ once normalised: $(head -4 "$W/ab.diff")"
diff "$T/preds.n.ll" "$W/preds_a.n.ll" > "$W/pin.diff" || bad "preds_a.ll normalised is not preds.n.ll: $(head -4 "$W/pin.diff")"
cmp -s "$W/preds_a.n.ll" "$W/value_b.n.ll" && bad "value_b.ll (one operand changed) is equal to preds_a.ll once normalised"
sh "$IRP" --norm > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "--norm without a file exited $rc, not 2"
if [ "$fails" -ne 0 ]; then
  echo "test_irpipe: $fails failure(s)"
  exit 1
fi
echo "test_irpipe: PASS (predecessor order normalised, an operand change kept, --norm usage)"
