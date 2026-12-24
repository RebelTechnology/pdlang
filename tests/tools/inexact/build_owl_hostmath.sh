#!/bin/sh
# Build the OWL `-fmath=host` map (owl_hostmath.c) natively from an OwlProgram checkout, into OUT_DIR:
#   OUT_DIR/libowl_hostmath.a   the 32 pdlang_* imports, OwlProgram's kernels and both table sets
#   OUT_DIR/hostmath_check      calls each import once and prints its value and what it maps to
#   OUT_DIR/kernel_err          the kernel accuracy table (kernel_err.c; `kernel_err --help`)
#   OUT_DIR/FwPowTable.h, FwLogTable.h  the firmware-size tables (pow 2^11, log 2^14), made by OwlProgram's own
#                               generators Tools/MakePowTable.c / Tools/MakeLogTable.c
#
# Usage (in the image, the checkout mounted by ci/container.sh):
#   PDLANG_OWLPROG_SRC=<OwlProgram> ci/container.sh run sh tests/tools/inexact/build_owl_hostmath.sh OUT_DIR
# OwlProgram's sources are compiled with its own compile.mk flags (-O3 -ffast-math), without ARM_CORTEX, so
# basicmaths.h maps no libm name and CMSIS-DSP builds its portable C; pdlang's files with -O2 and no fast-math.
# Nothing is written outside OUT_DIR.
set -eu

die () { echo "build_owl_hostmath.sh: $*" >&2; exit 1; }

[ $# -eq 1 ] || die "usage: build_owl_hostmath.sh OUT_DIR"
OUT=$1
OWL=${PDLANG_OWLPROG_SRC:-}
[ -n "$OWL" ] || die "PDLANG_OWLPROG_SRC is unset (the OwlProgram checkout; ci/container.sh mounts it)"
[ -f "$OWL/LibSource/fastpow.c" ] || die "$OWL/LibSource/fastpow.c not found: not an OwlProgram checkout"
HERE=$(cd "$(dirname "$0")" && pwd)
CC=${CC:-cc}
POW_PRECISION=11   # the firmware's pow table: 2048 entries
LOG_PRECISION=14   # the firmware's log table: 16384 entries

mkdir -p "$OUT/obj"
LIB="$OWL/LibSource"
DSP="$OWL/Libraries/CMSIS/DSP"
OWLFLAGS="-O3 -ffast-math -DNDEBUG -w"
CMSIS_INC="-I$DSP/Include -I$OWL/Libraries/CMSIS/Core/Include"

# the firmware-size tables, by OwlProgram's generators (MakeLogTable.c calls errx without <err.h>)
$CC -O2 -include err.h -o "$OUT/mkpow" "$LIB/fastpow.c" "$OWL/Tools/MakePowTable.c" -lm
$CC -O2 -include err.h -o "$OUT/mklog" "$LIB/fastlog.c" "$OWL/Tools/MakeLogTable.c" -lm
"$OUT/mkpow" $POW_PRECISION > "$OUT/FwPowTable.h"
"$OUT/mklog" $LOG_PRECISION > "$OUT/FwLogTable.h"

# OwlProgram's kernels
$CC $OWLFLAGS -I"$LIB" -I"$OWL/Source" -c "$LIB/fastpow.c" -o "$OUT/obj/fastpow.o"
$CC $OWLFLAGS -I"$LIB" -I"$OWL/Source" -c "$LIB/fastlog.c" -o "$OUT/obj/fastlog.o"
# On the device basicmaths.h (ARM_CORTEX and -ffast-math) also maps the logf inside fast_powf to fast_logf, so
# pow's log is the table kernel too; this build has no ARM_CORTEX, so it states that one mapping itself.
$CC $OWLFLAGS -I"$LIB" -I"$OWL/Source" '-Dlogf(x)=fast_logf(x)' -c "$LIB/basicmaths.c" -o "$OUT/obj/basicmaths.o"
$CC $OWLFLAGS $CMSIS_INC -c "$DSP/Source/FastMathFunctions/arm_sin_f32.c" -o "$OUT/obj/arm_sin_f32.o"
$CC $OWLFLAGS $CMSIS_INC -c "$DSP/Source/FastMathFunctions/arm_cos_f32.c" -o "$OUT/obj/arm_cos_f32.o"
$CC $OWLFLAGS $CMSIS_INC -c "$DSP/Source/CommonTables/arm_common_tables.c" -o "$OUT/obj/arm_common_tables.o"

# the two table sets and the map
$CC -O2 -Wall -I"$OUT" -DOWL_TAB_FW '-DOWL_POW_H="FwPowTable.h"' '-DOWL_LOG_H="FwLogTable.h"' \
  -c "$HERE/owl_tables.c" -o "$OUT/obj/owl_tables_fw.o"
$CC -O2 -Wall -I"$LIB" -DOWL_TAB_FB '-DOWL_POW_H="FastPowTable.h"' '-DOWL_LOG_H="FastLogTable.h"' \
  -c "$HERE/owl_tables.c" -o "$OUT/obj/owl_tables_fb.o"
$CC -O2 -Wall -I"$HERE" -I"$LIB" -I"$OWL/Source" -c "$HERE/owl_hostmath.c" -o "$OUT/obj/owl_hostmath.o"

rm -f "$OUT/libowl_hostmath.a"
ar rcs "$OUT/libowl_hostmath.a" "$OUT"/obj/*.o

$CC -O2 -Wall -I"$HERE" -o "$OUT/hostmath_check" "$HERE/hostmath_check.c" "$OUT/libowl_hostmath.a" -lm
$CC -O2 -Wall -I"$HERE" -o "$OUT/kernel_err" "$HERE/kernel_err.c" "$OUT/libowl_hostmath.a" -lm
echo "build_owl_hostmath.sh: built $OUT/libowl_hostmath.a, $OUT/hostmath_check, $OUT/kernel_err" \
  "(tables: pow $POW_PRECISION / log $LOG_PRECISION bits firmware, OwlProgram's headers fallback)"
