# The pdlang compliance test suite (contributors only; see tests/README.md).
#
#   make check          build missing goldens and patches, run every check, report (exit 1 on a FAIL);
#                       ROWS=<pattern> (below): the matching rows only
#   make golden         render every missing or stale golden the rows use (libpd, or hvcc's own C for the
#                       golden/hvcc*/ ones; tests/README.md), each twice: a golden whose two
#                       renders differ fails and is not kept (make check builds goldens the same way)
#   make golden-check   manual: render every existing golden a second time and fail on any difference (e.g. after
#                       a CI image change); ROWS=<pattern>: the goldens of the matching rows only
#   make golden-wasm-check   manual: build hvcc's C of each hvcc golden with emscripten, run it under wasmtime (the
#                       wasm oracle) and fail on any golden it does not reproduce (audio byte for
#                       byte, trace line-exact with a NaN equal to any NaN); ROWS=<pattern>: the hvcc goldens of
#                       the matching rows only
#
# A row's output and its goldens depend on its patch, on every abstraction file the patch loads, directly or through
# another abstraction (tools/absdeps.py: the folder of the file holding the box, the root patch's `declare -path`
# folders, the root patch's folder), on the patch's .events file and, for a patch with an argument or a qualified
# golden, on its row file (rules.mk): change an abstraction and `make check` renders each row that loads it, and its
# goldens, again.
#
# Each row renders pdlang's native build; each hvcc-golden row (a -hvcc row against golden/hvcc*/) also runs as two
# derived rows no row file writes: <row>-wasm32 (built with --target=wasm32, linked with host.c by wasi-sdk's clang,
# run under wasmtime, judged by the row's checks against the same golden) and <row>-thumbv7em (built for
# thumbv7em-none-eabihf and linked with host.c by arm-none-eabi-gcc, never run: the check `link`), and <row>-hb<N>
# (a unit patch's row with the host calling in blocks of N frames, from the HOST_BLOCKS arguments of cases/*.mk),
# and <row>-fmathhost (the row's build with -fmath=host and the libm map, judged against the row's own render, from
# the FMATH_HOST arguments), and <row>-fsingle, <row>-fmathowl and <row>-fsingleowl (the row's build with
# -fprecision=single, with -fmath=host linked with the OWL map OWL_HOSTMATH, or with both, judged by `tol` against the
# row's own render with the limits of the INEXACT arguments). tests/README.md.
#   make try ROW=<row> CHECK="<check> [args]" [REF=<file>]   run one check on one row against REF (default: its
#                       libpd golden), print the result
#   make golden/<folder>/<patch>.out   render that one golden (a `#off` row's, which `make golden` skips), twice,
#                       as `make golden` does
#   make validate       check cases/*.mk and deviations.tsv against each other and tests/checks/, the patches'
#                       folders, the arguments and golden qualifiers, and that each abstraction a row's patch
#                       loads exists
#   make extlib         build the C externals library for native, wasm32 and arm (as the -extlib rows link it) and
#                       the externals runtime alone, and run their own checks (tools/extlib.sh, below); PDLANG compiles its externals block's patches
#                       (default: the gates' debug build)
#   make coverage       both coverage measures, each failing below COVERAGE_TARGET (default 80%):
#                       behaviour (cells of the in-scope vanilla objects the rows exercise) and code (pdlang's
#                       source lines, from a build of pdlang with -C instrument-coverage; also exported per line,
#                       $(BUILD)/cov/pdlang.lcov, for tools/coverage.py covdiff). Needs PD_SRC (Pd 0.56-5's source;
#                       default below) and cargo, llvm-profdata, llvm-cov (the CI image). Without OWL_HOSTMATH,
#                       coverage-code skips the -fmathowl / -fsingleowl rows with one note (not a failure).
#   make clean          remove the build directory (patch builds and results)
#   make realclean      remove the build directory and the goldens (not the golden cache)
#   make golden-prune GOLDEN_CACHE=<dir> [DAYS=N]   remove the cache entries no golden of this tree uses whose last
#                       use is older than N days (default 14)
#   make golden-key GOLDEN_CACHE=<dir> ROW=<row>   print the cache key and manifest of each golden of the rows ROW
#                       matches (a pattern as in ROWS), and whether the cache holds it and when it was rendered;
#                       renders nothing
#
# make -j N runs rows in parallel. Builds and results go to $(BUILD), goldens to $(GOLDEN); git ignores both.
# Variables: PDLANG (the compiler, default: pdlang on PATH), LIBPD (default /opt/libpd), CC, ROWS, GOLDEN_CACHE
# (the shared golden cache's folder: a golden whose inputs an entry was rendered from is linked from it, not rendered;
# unset: no cache; tests/README.md "Golden cache"), OWL_HOSTMATH (an absolute path to the OWL map libowl_hostmath.a,
# tests/tools/inexact/build_owl_hostmath.sh, which the -fmathowl / -fsingleowl rows link; unset: those rows fail, naming it,
# except in coverage-code, which skips them). The environment variables PDLANG_FM_SRC and PDLANG_PLIB_SRC name the
# folders of the patches kept outside the repository (the SOURCE arguments, tests/README.md "Arguments"; unset: their
# rows fail, naming the variable, except in coverage-code, which skips them unless OWL_HOSTMATH is set).
# ROWS="<pattern> ..." runs `check` and `golden` on the rows whose name (`<patch>-<mode>`) matches one of the
# space-separated shell patterns (`*`, `?`, `[...]`, or make's `%` for `*`): `make check ROWS='p301*'`,
# `ROWS='%-hvcc'`, `ROWS='p164a_ramp-hvcc p301*-pdlang'`; their goldens only, and the report counts only them. A
# ROWS that matches no row is an error. `golden-wasm-check ROWS=...` verifies the hvcc goldens of the matching rows
# (an error when they have none). `validate` always checks every file (its checks are between the files), `try`
# takes its one ROW whatever ROWS is.
#
# The suite's inputs are at locations a run may set (tests/README.md "Running another repository's rows"), each an
# absolute path: CASES_DIR (the row files, default cases/), PATCHES_DIR (the patches, one folder per family, default
# patches/), DEVIATIONS (default deviations.tsv), CHECKS_DIR (the check scripts, default checks/) and ROOT_DIR (the
# folder the arguments' relative paths are relative to, EXT_PATH, ORACLE_C, ORACLE_INC, ORACLE_SHARED and ORACLE_ONLY; default the
# repository root). A run that sets them runs the rows they hold, and only those, with the goldens and the golden
# cache keyed as the suite's own: another repository's rows, with its own C linked into the oracle (ORACLE_C).

TESTS := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
BUILD ?= $(TESTS)/build
GOLDEN ?= $(TESTS)/golden
CASES_DIR ?= $(TESTS)/cases
PATCHES_DIR ?= $(TESTS)/patches
DEVIATIONS ?= $(TESTS)/deviations.tsv
CHECKS_DIR ?= $(TESTS)/checks
ROOT_DIR ?= $(abspath $(TESTS)/..)
$(foreach v,CASES_DIR PATCHES_DIR DEVIATIONS CHECKS_DIR ROOT_DIR,$(if $(filter /%,$($(v))),,$(error $(v)=$($(v)): \
    an absolute path (the rules run in the build folder))))

COVERAGE_TARGET ?= 80
# Pd's source for coverage-behaviour: PD_SRC; else tests/tools/pd_src.sh's cache when PDLANG_PD_SRC is set; else
# $(SCRATCH_DIR)/pdsrc when it holds the tree (the path AGENTS.md section 6 fills on the host,
# `PDLANG_PD_SRC=$SCRATCH_DIR/pdsrc sh tests/tools/pd_src.sh`, and the one a container run can see: ci/container.sh
# mounts the scratch dir, not the cache beside the reference store); else tests/tools/pd_src.sh. Expanded only by
# coverage-behaviour.
PD_SRC ?= $(if $(PDLANG_PD_SRC),$(shell sh $(TESTS)/../tests/tools/pd_src.sh 2>/dev/null),$(if \
    $(wildcard $(SCRATCH_DIR)/pdsrc/src/m_pd.h),$(SCRATCH_DIR)/pdsrc,$(shell sh $(TESTS)/../tests/tools/pd_src.sh 2>/dev/null)))
LLVM_BIN ?= /opt/llvm/bin
COV := $(BUILD)/cov

.PHONY: check golden golden-check golden-wasm-check golden-prune golden-key validate try clean realclean coverage coverage-behaviour coverage-code
# The goals run one after another (`make golden golden-check -j4`: two sub-makes at once would each build a missing
# golden, both writing its files and its hvcc work dir); each sub-make still runs its own rules with -j.
.NOTPARALLEL:
check golden golden-check golden-wasm-check golden-prune golden-key validate try:
	@mkdir -p $(BUILD) $(GOLDEN)
	@ln -sfn $(GOLDEN) $(BUILD)/golden
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(TESTS)/rules.mk TESTS=$(TESTS) $@

# make golden/<folder>/<patch>.out: one golden by its path (in $(GOLDEN)), rendered by its rule whether or not a row
# names it (a `#off` row's golden, cases/hostgui.mk), through the golden cache as any golden. FORCE: the sub-make
# decides whether it is up to date (with the default GOLDEN, tests/golden/, the path also names the file here).
.PHONY: FORCE
FORCE:
golden/%: FORCE
	@mkdir -p $(BUILD) $(GOLDEN)
	@ln -sfn $(GOLDEN) $(BUILD)/golden
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(TESTS)/rules.mk TESTS=$(TESTS) $@

# make extlib: the C externals library's checks that judge no row (tools/extlib.sh: classes vs descriptors, the three
# libraries' class lists and no runtime in them, the externals runtime's formatter, its init failures reaching the host, its start on a host's block, the ctx's one heap the instances share, its qrsqrt / qsqrt against Pd's bits, the arm library's references and the `.bss` of its runtime, the arm
# caps no descriptor bounds and their self-test, a compiled patch's externals block and heap block against the runtime's sizes on each target and two patches rendered on
# one allocation and on placed blocks, four ctxs of three objects with externals in one process each rendering as
# alone, three of them on three threads at once, and the print-hook table's 16 ctxs), on the class libraries rules.mk builds for the `-extlib*` rows ($(BUILD)/extlib/<target>/) and the runtime
# alone (build.sh --extrt-only, $(BUILD)/extrt/<target>/, what an object built with -fextrt=external links), each
# built again when a file of externals/ it comes from changes. The sub-make that builds them sets EXTLIB_ONLY=1, so
# rules.mk reads only these libraries' rules (not the row files, derived.mk, absdeps.mk or the rows' rules: the
# parse of every row's rules, about 30 s, is left to validate check). PDLANG (unset: the gates' debug build,
# $CARGO_TARGET_DIR/debug/pdlang) compiles the block checks' patches; ci/run.sh's tests leg runs it before validate check.
EXT_LIB_FILES := $(foreach t,native wasm32 arm,extlib/$(t)/libpdlang_ext.a extrt/$(t)/libpdlang_extrt.a)
.PHONY: extlib
extlib:
	@mkdir -p $(BUILD)
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(TESTS)/rules.mk TESTS=$(TESTS) EXTLIB_ONLY=1 $(EXT_LIB_FILES)
	@PDLANG='$(PDLANG)' sh $(TESTS)/tools/extlib.sh $(BUILD)/extlib $(BUILD)/extrt
	@$(CC) -std=c99 -O1 -Wall -Werror -I $(TESTS)/../externals/include -o $(BUILD)/test_extrt_objects $(TESTS)/../externals/test_extrt_objects.c -lm && $(BUILD)/test_extrt_objects > $(BUILD)/test_extrt_objects.log || { cat $(BUILD)/test_extrt_objects.log; echo "extlib: FAIL externals/test_extrt_objects.c"; exit 1; }; tail -n 1 $(BUILD)/test_extrt_objects.log

clean:
	rm -rf $(BUILD)

realclean: clean
	rm -rf $(GOLDEN)

coverage:
	@rc=0; $(MAKE) --no-print-directory coverage-behaviour || rc=1; \
	    $(MAKE) --no-print-directory coverage-code || rc=1; exit $$rc

coverage-behaviour:
	@test -n "$(PD_SRC)" || { echo "coverage: set PD_SRC=<Pd 0.56-5 source tree>"; exit 2; }
	@python3 $(TESTS)/tools/coverage.py behaviour --target $(COVERAGE_TARGET) \
	    --tsv $(TESTS)/../crates/pdlang-front/data/vanilla-0.56-5.tsv --scope $(TESTS)/../docs/VANILLA-SCOPE.md \
	    --pd-src $(PD_SRC) --patches $(PATCHES_DIR) $(sort $(wildcard $(CASES_DIR)/*.mk))

# An instrumented pdlang in its own target dir; every row compiled again with it in $(COV)/run (a fresh
# directory, so nothing is skipped as up to date); the profiles merged and summarised, and exported per line as
# $(COV)/pdlang.lcov (tools/coverage.py covdiff compares two runs' lines). The rows' compiles write into a pool of 8
# profiles that LLVM's runtime merges into under a lock (`%8m`): a per-process name (`%p`) is reused when the
# container's pids wrap (pid_max 32768) over a run's thousands of processes, and the later compile overwrote the
# earlier one's profile (about 100 of 3460 lost a run, so the line count moved from run to run).
# The -fmathowl / -fsingleowl rows link the OWL map: OWL_HOSTMATH (as for `check`) is passed on when set; unset, the
# run makes every other row (of ROWS, when given) as its goals in place of `check`, skips those rows with one
# `coverage code: note:` line and prints no check report (the rows' results are in $(COV)/run/results).
OWL_ROWS_RE := -f(mathowl|singleowl)$$
coverage-code:
	@mkdir -p $(COV) $(GOLDEN)
	cd $(TESTS)/.. && LLVM_PROFILE_FILE=$(COV)/cargo-%p.profraw RUSTFLAGS="-C instrument-coverage" \
	    cargo build --release --bin pdlang --target-dir $(COV)/target
	rm -rf $(COV)/run $(COV)/prof
	@mkdir -p $(COV)/run
	@ln -sfn $(GOLDEN) $(COV)/run/golden
	@if [ -n "$(OWL_HOSTMATH)" ]; then echo check > $(COV)/goals; else \
	    PATCHES_DIR=$(PATCHES_DIR) ROOT_DIR=$(ROOT_DIR) python3 $(TESTS)/tools/cases.py --rows \
	        $(if $(ROWS),--match '$(ROWS)') $(sort $(wildcard $(CASES_DIR)/*.mk)) | tr ' ' '\n' | grep . > $(COV)/rows.all; \
	    PATCHES_DIR=$(PATCHES_DIR) ROOT_DIR=$(ROOT_DIR) python3 $(TESTS)/tools/cases.py --missing-rows \
	        $(if $(ROWS),--match '$(ROWS)') $(sort $(wildcard $(CASES_DIR)/*.mk)) | tr ' ' '\n' > $(COV)/rows.missing; \
	    sed '/^$$/d' $(COV)/rows.missing | grep -vxFf - $(COV)/rows.all > $(COV)/rows; \
	    [ ! -s $(COV)/rows.missing ] || [ -z "$$(cat $(COV)/rows.missing)" ] || echo "coverage code: note: the source" \
	        "folder of $$(grep -c . $(COV)/rows.missing) rows is not set (their SOURCE arguments): they are skipped"; \
	    grep -Ev -- '$(OWL_ROWS_RE)' $(COV)/rows > $(COV)/goals; \
	    echo "coverage code: note: OWL_HOSTMATH unset, the $$(grep -Ec -- '$(OWL_ROWS_RE)' $(COV)/rows) -fmathowl /" \
	        "-fsingleowl rows are skipped (set it to the OWL map libowl_hostmath.a to run them)"; fi
	@test -s $(COV)/goals || { echo "coverage code: ROWS='$(ROWS)' leaves no row to run"; exit 2; }
	-@LLVM_PROFILE_FILE=$(COV)/prof/pdlang-%8m.profraw $(MAKE) --no-print-directory -C $(COV)/run \
	    -f $(TESTS)/rules.mk TESTS=$(TESTS) PDLANG=$(COV)/target/release/pdlang \
	    $(if $(OWL_HOSTMATH),OWL_HOSTMATH=$(OWL_HOSTMATH)) $$(cat $(COV)/goals) > $(COV)/run.log 2>&1
	@$(LLVM_BIN)/llvm-profdata merge -sparse -o $(COV)/pdlang.profdata $(COV)/prof/*.profraw
	@$(LLVM_BIN)/llvm-cov export -summary-only -instr-profile=$(COV)/pdlang.profdata \
	    -ignore-filename-regex='(^|/)(tests?|.*_tests?)(/|\.rs$$)|/rustc/|\.cargo/|/registry/' \
	    $(COV)/target/release/pdlang > $(COV)/summary.json
	@$(LLVM_BIN)/llvm-cov export -format=lcov -instr-profile=$(COV)/pdlang.profdata \
	    -ignore-filename-regex='(^|/)(tests?|.*_tests?)(/|\.rs$$)|/rustc/|\.cargo/|/registry/' \
	    $(COV)/target/release/pdlang > $(COV)/pdlang.lcov
	@echo "coverage code: per-line export $(COV)/pdlang.lcov"
	@python3 $(TESTS)/tools/coverage.py code --target $(COVERAGE_TARGET) $(COV)/summary.json
