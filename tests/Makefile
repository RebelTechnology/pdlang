# The pdlang compliance test suite (contributors only; see tests/README.md).
#
#   make check          build missing goldens and patches, run every check, report (exit 1 on a FAIL)
#   make golden         render every missing or stale golden the rows use (libpd), each twice: a golden whose two
#                       renders differ fails and is not kept (make check builds goldens the same way)
#   make golden-check   manual: render every existing golden a second time and fail on any difference (e.g. after
#                       a CI image change)
#   make try ROW=<row> CHECK="<check> [args]" [GOLDEN=<file>]   run one check on one row, print the result
#   make validate       check cases/*.mk and deviations.tsv against each other and tests/checks/
#   make coverage       both coverage measures, each failing below COVERAGE_TARGET (default 80%):
#                       behaviour (cells of the in-scope vanilla objects the rows exercise) and code (pdlang's
#                       source lines, from a build of pdlang with -C instrument-coverage). Needs PD_SRC (Pd 0.56-5's
#                       source; default: harness/pd_src.sh) and cargo, llvm-profdata, llvm-cov (the CI image).
#   make clean          remove the build directory (patch builds and results)
#   make realclean      remove the build directory and the goldens
#
# make -j N runs rows in parallel. Builds and results go to $(BUILD), goldens to $(GOLDEN); git ignores both.
# Variables: PDLANG (the compiler, default: pdlang on PATH), LIBPD (default /opt/libpd), CC.

TESTS := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
BUILD ?= $(TESTS)/build
GOLDEN ?= $(TESTS)/golden

COVERAGE_TARGET ?= 80
PD_SRC ?= $(shell sh $(TESTS)/../harness/pd_src.sh 2>/dev/null)
LLVM_BIN ?= /opt/llvm/bin
COV := $(BUILD)/cov

.PHONY: check golden golden-check validate try clean realclean coverage coverage-behaviour coverage-code
check golden golden-check validate try:
	@mkdir -p $(BUILD) $(GOLDEN)
	@ln -sfn $(GOLDEN) $(BUILD)/golden
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(TESTS)/rules.mk TESTS=$(TESTS) $@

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
	    --tsv $(TESTS)/../harness/forms/vanilla-0.56-5.tsv --scope $(TESTS)/../docs/VANILLA-SCOPE.md \
	    --pd-src $(PD_SRC) --patches $(TESTS)/patches $(sort $(wildcard $(TESTS)/cases/*.mk))

# An instrumented pdlang in its own target dir; every row compiled again with it in $(COV)/run (a fresh
# directory, so nothing is skipped as up to date); the profiles merged and summarised.
coverage-code:
	@mkdir -p $(COV) $(GOLDEN)
	cd $(TESTS)/.. && LLVM_PROFILE_FILE=$(COV)/cargo-%p.profraw RUSTFLAGS="-C instrument-coverage" \
	    cargo build --release --bin pdlang --target-dir $(COV)/target
	rm -rf $(COV)/run $(COV)/prof
	@mkdir -p $(COV)/run
	@ln -sfn $(GOLDEN) $(COV)/run/golden
	-@LLVM_PROFILE_FILE=$(COV)/prof/pdlang-%p.profraw $(MAKE) --no-print-directory -C $(COV)/run \
	    -f $(TESTS)/rules.mk TESTS=$(TESTS) PDLANG=$(COV)/target/release/pdlang check > $(COV)/run.log 2>&1
	@$(LLVM_BIN)/llvm-profdata merge -sparse -o $(COV)/pdlang.profdata $(COV)/prof/*.profraw
	@$(LLVM_BIN)/llvm-cov export -summary-only -instr-profile=$(COV)/pdlang.profdata \
	    -ignore-filename-regex='(^|/)(tests?|.*_tests?)(/|\.rs$$)|/rustc/|\.cargo/|/registry/' \
	    $(COV)/target/release/pdlang > $(COV)/summary.json
	@python3 $(TESTS)/tools/coverage.py code --target $(COVERAGE_TARGET) $(COV)/summary.json
