#!/bin/sh
# externals/ext_pool_check.sh: the Cortex-M caps of the externals runtime that no descriptor bounds, against the use of the
# lowered classes.
#
#   ci/container.sh run sh externals/ext_pool_check.sh [--self-test]
#   ci/container.sh run sh externals/ext_pool_check.sh [--self-test] --classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... --desc-dir DIR
#
# `--shared SOURCE` is a shared source of the library (externals/build.sh --shared, relative to --src); without one, the
# `shared` lines of DIR/manifest.txt when DIR holds a library manifest.
#
# A compiled patch lays the runtime's state out in a block it sizes from its boxes' descriptors (the heap, the object pool
# and the class, method, instance, let, signal and clock tables: `ExtClass::extrt_counts`, docs/STATE-ABI.md "C externals as
# units"), except three tables no descriptor bounds: the symbol table, its characters and the perform-chain words of one
# instance. Those take a fixed value per target, on thumbv7em the `-D` flags `MAX_SYMS`, `SYM_CHARS` and `CHAIN_WORDS` of
# the `arm` case of externals/build.sh, which the compiler mirrors. A class added later that needs more misbehaves on the
# device only, so this check measures the use of every lowered class (`sh externals/build.sh classes`) in one native
# runtime, reads those arm values out of build.sh (a changed flag moves the check) and prints
#
#   pool | measured | arm value | headroom
#
# for the symbols, the symbol characters and the chain words of one instance. It exits 1 and names each whose measured use
# is above its arm value, 0 when none is. It also exits 1 naming each lowered class of which the host program made no
# instance (with 0, 1 or 2 creation atoms of 1): such a class adds nothing to the figures. The object pool, the named methods of one class, the signals of one instance and
# the heap are information lines: the compiler sizes them per patch, so no class outgrows them.
#
# With `--classes FILE --src DIR [--inc DIR]...` the classes are those of an externals library kept outside this tree, given as
# externals/build.sh takes them (the `<class>:<source>` items of FILE, each source relative to DIR, e.g. the pdlang-cyclone
# repository's `make lib` list), and `--desc-dir DIR` holds their descriptors. The library is built for native with those
# options. The tree's 3 classes are not measured then.
#
# `--known FILE` (not with --self-test): the pools a library is known to outgrow, one `<pool label>|<measured>|<why>` line each
# (`#` comments). A checked pool above its arm value but at or below its known measured use is a `KNOWN:` line, not a failure;
# above the known use, or a pool FILE does not name, it fails as without --known. A library records an outgrown pool there
# while the arm values or the class are changed, and any further growth still fails the check. A line naming a pool this
# check no longer holds to a cap (`object pool`, `object pool of <class>`, `methods of one class`, `signals of one
# instance`) is reported as unchecked, one `known (not checked): ...` line each, never a failure.
#
# The measurement: the host program is generated into $SCRATCH_DIR from the descriptors (the setup function of each class),
# `#include`s extrt.c built for introspection (-DEXTRT_DESCRIBE, whose static state `pdlang_ext_reset` lays out for the
# oversized -D counts below), runs every setup in one runtime, creates one instance of each class and runs its `dsp`
# method; its `main` is externals/ext_pool_main.inc. The object pool line is the largest class struct (the larger of the
# runtime's `class_new` size and the descriptor's `size`) rounded up to 16 as `pd_new` does, and that times the 32
# instances one patch holds (ext_boxes, crates/pdlang-control/src/control/ext_q.rs).
#
# --self-test: runs the check on the tree, then once per checked pool on a copy of build.sh's values with that pool at its
# measured use (must pass) and one below it (must exit 1 naming the pool), then with a --known file naming only unchecked
# pools at a use of 1 (must pass, a `known (not checked)` line each), then measures again with one instance slot (must
# exit 1 naming the last class, of which no instance is made). Exit 0 when every case behaves.
#
# Environment: SCRATCH_DIR (required); CC (default cc); EXT_POOL_BUILD_SH (the file the arm values are read from, default
# externals/build.sh) and EXT_POOL_DESC_DIR (descriptors read before externals/descriptors, a class not in it is read from
# there) are for the self-test and for trying a changed value. Exit 2: a setup error (no SCRATCH_DIR, a build that fails).
set -u

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
build_sh=${EXT_POOL_BUILD_SH:-$root/externals/build.sh}
desc_over=${EXT_POOL_DESC_DIR:-}
desc_dir=$root/externals/descriptors
INSTANCES=128
# the instance slots of the host program (measure); the self-test lowers it to leave classes without an instance
max_inst=3072
# the labels of the pools held to an arm value; any other label of a --known file is reported as unchecked
CHECKED="symbols|symbol characters|chain words of one instance"

usage="usage: sh externals/ext_pool_check.sh [--self-test | --known FILE] [--classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... --desc-dir DIR]"
mode=check
# the outside library (--classes): its list, its source dir, its build.sh options and its descriptors
lib_classes=
lib_src=
lib_inc=
lib_shared=
lib_desc=
known=
while [ $# -gt 0 ]; do
  case "$1" in
    --self-test) mode=self ;;
    --classes) lib_classes=${2:-}; shift ;;
    --src) lib_src=${2:-}; shift ;;
    --inc) lib_inc="$lib_inc --inc ${2:-}"; shift ;;
    --shared) lib_shared="$lib_shared --shared ${2:-}"; shift ;;
    --desc-dir) lib_desc=${2:-}; shift ;;
    --known) known=${2:-}; shift ;;
    *) echo "$usage" >&2; exit 2 ;;
  esac
  shift
done
if [ -n "$lib_classes$lib_src$lib_desc" ]; then
  [ -f "$lib_classes" ] && [ -d "$lib_src" ] && [ -d "$lib_desc" ] \
    || { echo "ext_pool_check: --classes FILE, --src DIR and --desc-dir DIR go together ($usage)" >&2; exit 2; }
  desc_dir=$lib_desc
  # without --shared, the `shared` lines of the library's manifest (DIR/manifest.txt, tests/tools/ext_descgen.py read_manifest)
  if [ -z "$lib_shared" ] && [ -f "$lib_src/manifest.txt" ]; then
    lib_shared=$(awk '$1 == "shared" && !/\|/ { printf " --shared %s", $2 }' "$lib_src/manifest.txt")
  fi
fi
if [ -n "$known" ]; then
  [ "$mode" = check ] && [ -f "$known" ] || { echo "ext_pool_check: --known FILE needs a file, and no --self-test ($usage)" >&2; exit 2; }
fi

# known_use LABEL: the known measured use of the pool LABEL in the --known file, empty when none
known_use () {
  [ -n "$known" ] || return 0
  awk -F '|' -v l="$1" '!/^ *#/ && $1 == l { print $2; exit }' "$known"
}

# known_unchecked: one line per --known line whose label is not a checked pool
known_unchecked () {
  [ -n "$known" ] || return 0
  awk -F '|' -v checked="$CHECKED" -v f="$known" '
    BEGIN { n = split(checked, c, "|"); for (i = 1; i <= n; i++) ok[c[i]] = 1 }
    !/^ *#/ && NF >= 2 && !($1 in ok) {
      printf "known (not checked): %s|%s in %s: the compiler sizes this pool per patch, so it is information only\n", $1, $2, f
    }' "$known"
}

if [ -z "${SCRATCH_DIR:-}" ]; then
  echo "ext_pool_check: SCRATCH_DIR is not set" >&2
  exit 2
fi
w=$SCRATCH_DIR/pdlang_ext_pool
mkdir -p "$w" || exit 2

die () { echo "ext_pool_check: $*" >&2; exit 2; }

# desc_file CLASS DIR: the descriptor of CLASS, from DIR when it holds one, else the tree's
desc_file () {
  if [ -n "$2" ] && [ -r "$2/$1.desc" ]; then echo "$2/$1.desc"; else echo "$desc_dir/$1.desc"; fi
}

# measure: builds the native library and the host program, runs it; the figures are in $w/measure.out
measure () {
  rm -rf "$w/lib" "$w/measure.c" "$w/measure" "$w/measure.out"
  if [ -n "$lib_classes" ]; then
    # shellcheck disable=SC2086
    sh "$root/externals/build.sh" native "$w/lib" --classes "$lib_classes" --src "$lib_src" $lib_inc $lib_shared --lib pdlang_pool_check \
      > "$w/build.log" 2>&1 || { tail -n 20 "$w/build.log"; die "externals/build.sh native --classes $lib_classes failed"; }
    # shellcheck disable=SC2013
    classes=$(for e in $(cat "$lib_classes"); do echo "${e%%:*}"; done)
  else
    sh "$root/externals/build.sh" native "$w/lib" > "$w/build.log" 2>&1 || { tail -n 20 "$w/build.log"; die "externals/build.sh native failed"; }
    classes=$(sh "$root/externals/build.sh" classes)
  fi
  {
    echo '#include "'"$root"'/externals/extrt/extrt.c"'
    echo '#include <stdio.h>'
    for c in $classes; do
      s=$(awk '$1 == "setup" {print $2; exit}' "$(desc_file "$c" "$desc_over")")
      [ -n "$s" ] || die "no setup line in the descriptor of $c"
      echo "extern void $s(void);"
    done
    echo 'static struct { const char *name; void (*setup)(void); } cls[] = {'
    for c in $classes; do
      s=$(awk '$1 == "setup" {print $2; exit}' "$(desc_file "$c" "$desc_over")")
      echo "  {\"$c\", $s},"
    done
    echo '};'
    cat "$here/ext_pool_main.inc"
  } > "$w/measure.c"
  objs=$(ls "$w"/lib/obj/*.o | grep -v '/extrt\.o$')
  # the introspection build's static state (-DEXTRT_DESCRIBE) with oversized counts, so that every class fits and the use
  # is read, not capped; -w: the vendored sources are not ours; --gc-sections: a shared source's functions no class
  # reaches (and what they call) are left out; MAX_INST: each class is tried with 0, 1 and 2 creation atoms, and a
  # failed try keeps its instance slot, so three per class
  # shellcheck disable=SC2086
  "${CC:-cc}" -O1 -w -DEXTRT_DESCRIBE -DMAX_CLASSES=1024 -DMAX_INST="$max_inst" -DMAX_LETS=2048 -DMAX_SYMS=4096 -DSYM_CHARS=65536 \
    -DMAX_METHODS=128 -DEXTRT_HEAP_BYTES=67108864 -DEXTRT_OBJ_BYTES=16777216 -DMAX_KEEP=256 -I "$root/externals/include" \
    -o "$w/measure" "$w/measure.c" $objs -lm -Wl,--gc-sections > "$w/cc.log" 2>&1 || { tail -n 20 "$w/cc.log"; die "the host program does not compile"; }
  "$w/measure" > "$w/measure.out" || die "the host program failed"
  grep -v '^m ' "$w/measure.out"
  nl=$(echo "$classes" | wc -l)
  [ "$(mget classes 1)" = "$nl" ] && [ "$(mget classes 2)" = "$nl" ] || die "the host program made $(mget classes 1) classes of $nl lowered"
  echo "ext_pool_check: $nl classes measured (${lib_classes:-the tree's, externals/build.sh classes}; descriptors ${desc_over:+$desc_over, then }$desc_dir)"
}

# mget KEY FIELD: field FIELD (1 = the first after the key) of the `m KEY` line of the measurement
mget () { awk -v k="$1" -v f="$2" '$1 == "m" && $2 == k {print $(2 + f); exit}' "$w/measure.out"; }

# compute_pools: $w/pools.txt, one `NAME|label|measured|what` line per checked pool, $w/info.txt (the pools sized per
# patch) and $w/notes.txt, from the measurement and the descriptors
compute_pools () {
  maxsz=0
  maxcls=
  : > "$w/notes.txt"
  hbig=0
  hcls=
  for c in $classes; do
    f=$(desc_file "$c" "$desc_over")
    dsz=$(awk '$1 == "size" {print $2; exit}' "$f")
    csz=$(awk -v c="$c" '$1 == "m" && $2 == "csize" && $3 == c {print $4; exit}' "$w/measure.out")
    [ -n "$dsz" ] && [ -n "$csz" ] || die "no size for $c (descriptor $f)"
    sz=$csz
    if [ "$dsz" -ne "$csz" ]; then
      echo "note: $c: the descriptor says size $dsz, the class_new of the compiled class recorded $csz (the larger counts)" >> "$w/notes.txt"
      [ "$dsz" -gt "$sz" ] && sz=$dsz
    fi
    if [ "$sz" -gt "$maxsz" ]; then maxsz=$sz; maxcls=$c; fi
    hc=$(awk '$1 == "heap_ctor" && $2 == "const" {print $3; exit}' "$f")
    hm=$(awk '$1 == "heap_msg" {print $2; exit}' "$f")
    [ -n "$hc" ] || echo "note: $c: heap_ctor is not a constant, not counted in the heap line" >> "$w/notes.txt"
    h=$(( ${hc:-0} + ${hm:-0} ))
    if [ "$h" -gt "$hbig" ]; then hbig=$h; hcls=$c; fi
  done
  rounded=$(( (maxsz + 15) / 16 * 16 ))
  {
    echo "MAX_SYMS|symbols|$(mget syms 1)|symbols interned by the setups and one instance of each class"
    echo "SYM_CHARS|symbol characters|$(mget chars 1)|characters of those symbols"
    echo "CHAIN_WORDS|chain words of one instance|$(mget chain 1)|perform-chain words of $(mget chain 2)"
  } > "$w/pools.txt"
  {
    echo "object pool (information only): the largest struct is $maxsz B ($maxcls), $rounded B in the pool, $(( rounded * INSTANCES )) B for $INSTANCES such boxes"
    echo "methods of one class (information only): $(mget methods 1), the named methods of $(mget methods 2)"
    echo "signals of one instance (information only): $(mget sig 1), the signal records of $(mget sig 2)"
    if [ "$hbig" -gt 0 ]; then
      echo "heap (information only): $hcls needs $hbig B of heap per box; heap peak of one instance of each class: $(mget heap_peak 1) B"
    fi
    echo "(each sized per patch by the compiler, in the patch's externals block)"
  } > "$w/info.txt"
}

# armval NAME FILE: the value of -DNAME= in the arm case of the build script FILE
armval () {
  sed -n '/^arm)$/,/^  ;;$/p' "$2" | grep -o -- "-D$1=[0-9][0-9]*" | head -n 1 | cut -d= -f2
}

# check_pools BUILDSH: the table; returns 1 when a pool is exceeded
check_pools () {
  bsh=$1
  nfail=0
  nknown=0
  failed=
  printf '%-28s %9s %10s %9s  %s\n' pool measured "arm value" headroom use
  while IFS='|' read -r name label measured what; do
    arm=$(armval "$name" "$bsh")
    [ -n "$arm" ] || { echo "ext_pool_check: no -D$name=<n> in the arm case of $bsh" >&2; return 2; }
    printf '%-28s %9s %10s %9s  %s\n' "$label" "$measured" "$arm" "$(( arm - measured ))" "$what"
    if [ "$measured" -gt "$arm" ]; then
      ku=$(known_use "$label")
      if [ -n "$ku" ] && [ "$measured" -le "$ku" ]; then
        nknown=$(( nknown + 1 ))
        echo "KNOWN: $label: measured $measured is above the arm value $arm (-D$name in $bsh), at or below the known $ku of $known"
      else
        nfail=$(( nfail + 1 ))
        failed="$failed
FAIL: $label: measured $measured is above the arm value $arm (-D$name in $bsh): $what${ku:+ (above the known $ku of $known)}"
      fi
    fi
  done < "$w/pools.txt"
  # a lowered class the host program made no instance of (with 0, 1 or 2 creation atoms) adds nothing to the figures
  for c in $(awk '$1 == "m" && $2 == "noinst" {print $3}' "$w/measure.out"); do
    nfail=$(( nfail + 1 ))
    failed="$failed
FAIL: no instance of the class $c: the host program made none with 0, 1 or 2 creation atoms, so its use is not measured"
  done
  cat "$w/info.txt"
  known_unchecked
  cat "$w/notes.txt"
  if [ "$nfail" -gt 0 ]; then
    echo "$failed" | sed '1{/^$/d;}'
    echo "ext_pool_check: FAIL ($nfail pool(s) exceeded or class(es) not measured)"
    return 1
  fi
  if [ "$nknown" -gt 0 ]; then
    echo "ext_pool_check: PASS (the measured use of the lowered classes fits every checked cap of the arm library but the $nknown known in $known)"
  else
    echo "ext_pool_check: PASS (the measured use of the lowered classes fits every checked cap of the arm library)"
  fi
  return 0
}

# lowered_build_sh NAME VALUE OUT: a copy of the build script with -DNAME= set to VALUE
lowered_build_sh () {
  sed "s/-D$1=[0-9][0-9]*/-D$1=$2/" "$build_sh" > "$3"
}

self_test () {
  ncase=0
  bad=0
  echo "== self-test: the tree"
  compute_pools
  if check_pools "$build_sh" > "$w/st.out" 2>&1; then
    tail -n 1 "$w/st.out"
  else
    cat "$w/st.out"
    echo "self-test: the tree itself fails the check"
    bad=$(( bad + 1 ))
  fi
  ncase=$(( ncase + 1 ))
  # its own names and its own copy of the list: check_pools reads $w/pools.txt with the variables of its loop
  cp "$w/pools.txt" "$w/st_pools.txt"
  while IFS='|' read -r sname slabel smeas swhat; do
    echo "== self-test: $slabel at its measured use ($smeas) passes, at $(( smeas - 1 )) fails"
    lowered_build_sh "$sname" "$smeas" "$w/st_build.sh"
    ncase=$(( ncase + 1 ))
    if ! check_pools "$w/st_build.sh" > "$w/st.out" 2>&1; then
      grep -E '^FAIL' "$w/st.out"
      echo "self-test: BAD: a pool exactly at its use was refused"
      bad=$(( bad + 1 ))
    fi
    lowered_build_sh "$sname" "$(( smeas - 1 ))" "$w/st_build.sh"
    ncase=$(( ncase + 1 ))
    check_pools "$w/st_build.sh" > "$w/st.out" 2>&1
    rc=$?
    if [ "$rc" -eq 1 ] && grep -q "^FAIL: $slabel: " "$w/st.out"; then
      grep -E "^FAIL: $slabel: " "$w/st.out"
    else
      echo "self-test: BAD: one below the use gave exit $rc and no FAIL line naming '$slabel'"
      bad=$(( bad + 1 ))
    fi
  done < "$w/st_pools.txt"
  echo "== self-test: a --known file naming only pools sized per patch, at a use of 1"
  {
    echo "object pool|1|sized per patch"
    echo "object pool of $(echo "$classes" | head -n 1)|1|sized per patch"
    echo "methods of one class|1|sized per patch"
    echo "signals of one instance|1|sized per patch"
  } > "$w/st_known.txt"
  known=$w/st_known.txt
  ncase=$(( ncase + 1 ))
  check_pools "$build_sh" > "$w/st.out" 2>&1
  rc=$?
  known=
  nk=$(grep -c '^known (not checked): ' "$w/st.out")
  if [ "$rc" -eq 0 ] && [ "$nk" -eq 4 ]; then
    grep -E '^known \(not checked\): ' "$w/st.out"
  else
    echo "self-test: BAD: a --known file of unchecked pools gave exit $rc and $nk 'known (not checked)' lines, not 0 and 4"
    bad=$(( bad + 1 ))
  fi
  echo "== self-test: a host program of one instance slot leaves the classes after the first without one, which fails naming them"
  max_inst=1
  measure > "$w/st.out" 2>&1 || { cat "$w/st.out"; die "the one-slot measurement failed"; }
  compute_pools
  ncase=$(( ncase + 1 ))
  check_pools "$build_sh" > "$w/st.out" 2>&1
  rc=$?
  last=$(echo "$classes" | tail -n 1)
  if [ "$rc" -eq 1 ] && grep -q "^FAIL: no instance of the class $last: " "$w/st.out"; then
    grep -E '^FAIL: no instance of the class ' "$w/st.out"
  else
    echo "self-test: BAD: one instance slot gave exit $rc and no FAIL line naming the class $last"
    bad=$(( bad + 1 ))
  fi
  if [ "$bad" -eq 0 ]; then
    echo "ext_pool_check: self-test OK ($ncase cases)"
    return 0
  fi
  echo "ext_pool_check: self-test FAILED ($bad of $ncase cases)"
  return 1
}

measure
if [ "$mode" = self ]; then
  self_test
  exit $?
fi
compute_pools
check_pools "$build_sh"
exit $?
