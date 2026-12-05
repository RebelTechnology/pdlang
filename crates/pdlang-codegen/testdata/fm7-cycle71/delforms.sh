#!/bin/bash
# cycle 71 (w1-fm7): re-run w2-forms1's 18 delay form probes (harness/forms/probes/f70_del*.pd, READ-ONLY here) with a
# given pdlang binary. Run INSIDE the image from the worktree root:
#   bash crates/pdlang-codegen/testdata/fm7-cycle71/delforms.sh <PDLANG_BIN> <SCRATCH> <TAG>
# 16 control rows (the 15 f70_del rows of the forms gate's batch-1 ctl list + del18 @it8, the iteration count of the
# cycle-70 judge's del18_repro.log) through control_vectors.py --pdlang (hvcc native + emcc vs golden, pdlang native +
# wasm + ARM link), then del14 / del15 through render-emit-ctx (refused / hvcc rejects: the first error line is
# printed). A record: that list (harness/forms/ctlvec-rows.txt) and the probes' hand goldens (<stem>.golden.txt) are
# no longer in the tree (the rows are tests/cases/hvfctl.mk's), so the script runs only in a checkout that has them.
BIN=$1; S=$2; TAG=${3:-x}
F=harness/forms/probes
mkdir -p "$S"
args=()
while read -r flag spec; do
  [ -n "$flag" ] && args+=("$flag" "$spec")
done < <(grep 'f70_del' harness/forms/ctlvec-rows.txt)
args+=(--probe-it "8:$F/f70_del18.pd")
python3 harness/control_vectors.py --pdlang "$BIN" --jobs 4 --only test_print --scratch "$S/delforms_$TAG" "${args[@]}"
rc=$?
for st in del14 del15; do
  "$BIN" render-emit-ctx "$F/f70_$st.pd" "$S/delforms_$TAG/$st.o" > "$S/delforms_$TAG/$st.err" 2>&1
  echo "f70_$st render-emit-ctx rc=$? :: $(grep -m1 -iE 'failed|error' "$S/delforms_$TAG/$st.err" | cut -c1-220)"
done
echo "delforms control_vectors rc=$rc"
