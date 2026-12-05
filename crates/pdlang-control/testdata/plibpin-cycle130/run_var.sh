#!/bin/sh
# Cycle 130 (w3-plibpin): render variant NAME (variants.py) driven in both pd modes and check Pd is unchanged.
#   SCRATCH_DIR=... sh crates/pdlang-control/testdata/plibpin-cycle130/run_var.sh NAME SEO
# Needs run_rows.sh's base run first ($SCRATCH_DIR/plibpin/base_<mode>). Log: logs/var_<NAME>.txt.
set -u
E=crates/pdlang-control/testdata/plibpin-cycle130
NAME=$1
SEO=$2
V=$SCRATCH_DIR/plibpin/var
python3 $E/variants.py "$V" "$NAME" > /dev/null || exit 1
L=$E/logs/var_$NAME.txt
: > "$L"
for mode in libpd pdlang; do
  W=$SCRATCH_DIR/plibpin/var_${NAME}_$mode
  bash ci/run.sh plibpd --mode "$mode" --rows "$V/$NAME.rows" --work "$W" > "$W.log" 2>&1
  echo "$mode rc=$?" >> "$L"
  grep "^$SEO " "$W.log" >> "$L"
  python3 $E/cmp_pd.py "$SCRATCH_DIR/plibpin/base_$mode" "$W" "$mode" "$SEO" >> "$L"
  python3 $E/firstdiff.py "$W" "$mode" "$SEO" >> "$L"
done
cat "$L"
