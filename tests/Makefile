# The pdlang compliance test suite (contributors only; see tests/README.md).
#
#   make check          build missing goldens and patches, run every check, report (exit 1 on a FAIL)
#   make golden         render every golden the rows use (libpd)
#   make golden-check   render every golden a second time and fail on any difference
#   make try ROW=<row> CHECK="<check> [args]" [GOLDEN=<file>]   run one check on one row, print the result
#   make validate       check cases/*.mk and deviations.tsv against each other and tests/checks/
#   make clean          remove the build directory (patch builds and results)
#   make clean-golden   remove the goldens
#
# make -j N runs rows in parallel. Builds and results go to $(BUILD), goldens to $(GOLDEN); git ignores both.
# Variables: PDLANG (the compiler, default: pdlang on PATH), LIBPD (default /opt/libpd), CC.

TESTS := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
BUILD ?= $(TESTS)/build
GOLDEN ?= $(TESTS)/golden

.PHONY: check golden golden-check validate try clean clean-golden
check golden golden-check validate try:
	@mkdir -p $(BUILD) $(GOLDEN)
	@ln -sfn $(GOLDEN) $(BUILD)/golden
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(TESTS)/rules.mk TESTS=$(TESTS) $@

clean:
	rm -rf $(BUILD)

clean-golden:
	rm -rf $(GOLDEN)
