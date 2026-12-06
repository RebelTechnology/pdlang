#!/bin/bash
# cycle 85 (w1-init): the probes pdlang must REFUSE (and the batch-15 symbolatom / until rows), each with
# `BIN render-emit-ctx` (native ctx ABI; rc + the diagnostic line). Inside the image, from the worktree root:
#   bash crates/pdlang-codegen/testdata/init-cycle85/refusals85.sh <PDLANG_BIN> <SCRATCH>
set -u
BIN=$1; S=$2
P=crates/pdlang-codegen/testdata/init-cycle85/ctl
F=harness/forms/probes
mkdir -p "$S/ref85"
for pd in $P/p85_hv14.pd $P/p85_hv16.pd $P/p85_hv19.pd $P/p85_hv20.pd $P/p85_lb26.pd $P/p85_lb28.pd \
          $F/f84_sa01.pd $F/f84_sa02.pd $F/f84_sa03.pd $F/f84_sa04.pd $F/f84_sa05.pd $F/f84_sa06.pd $F/f84_sa07.pd \
          $F/f84_sa08.pd $F/f84_lb10.pd $F/f84_un13.pd; do
  st=$(basename "$pd" .pd)
  out=$("$BIN" render-emit-ctx "$pd" "$S/ref85/$st.o" 2>&1 >/dev/null)
  rc=$?
  echo "$st rc=$rc :: $(echo "$out" | grep -v '^warning' | head -1)"
done
