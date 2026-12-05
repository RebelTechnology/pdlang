# Cycle 166 (B57): the bad-connect probes in each pd mode vs vanilla Pd (libpd) with harness/plibpd.py (pd vs
# pdlang, no hvcc: hvcc refuses every probe), the hvcc verdict, and the driver's stderr per mode (the warning
# lines; hvcc mode: the refusal). Run in the image from the repo root with a debug pdlang built
# (`ci/container.sh run cargo build`):
#   ci/container.sh run sh crates/pdlang-front/testdata/badconn-cycle166/run_probes.sh <pdlang> <outdir>
# Output under <outdir>: plibpd-<mode>.txt / .json, hvcc_verdict.txt, driver.txt.
BIN=$1
OUT=$2
E=crates/pdlang-front/testdata/badconn-cycle166
mkdir -p "$OUT"
for mode in libpd pdlang; do
  python3 harness/plibpd.py --rows $E/rows.txt --mode $mode --bin "$BIN" --work "$OUT/work-$mode" \
    --json "$OUT/plibpd-$mode.json" > "$OUT/plibpd-$mode.txt" 2>&1
  echo "plibpd $mode rc=$?" >> "$OUT/plibpd-$mode.txt"
done
/opt/hvcc-venv/bin/python $E/hvcc_verdict.py "$OUT/hv" $E/probes/pbc_*/pbc_*.pd > "$OUT/hvcc_verdict.txt" 2>&1
: > "$OUT/driver.txt"
for p in $E/probes/pbc_*/pbc_*.pd; do
  for mode in hvcc libpd pdlang; do
    echo "== $p -fcompat=$mode" >> "$OUT/driver.txt"
    "$BIN" "$p" -fcompat=$mode -o "$OUT/x.o" >> "$OUT/driver.txt" 2>&1
    echo "rc=$?" >> "$OUT/driver.txt"
  done
done
