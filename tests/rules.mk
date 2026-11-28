# Build rules of the test suite, run by tests/Makefile inside the build directory.
# The rows are in cases/*.mk.

PDLANG ?= pdlang
LIBPD ?= /opt/libpd
CC ?= cc
SR ?= 48000
# 1.003 s at 48 kHz, as harness/plibpd.py renders: 20 periods of a [metro 50], and silence after tests/input.h's
# 4096 input frames.
FRAMES ?= 48128

PDLANG_BIN := $(shell command -v $(PDLANG))
ifneq ($(filter check golden golden-check try,$(MAKECMDGOALS)),)
ifeq ($(PDLANG_BIN),)
$(error pdlang not found: set PDLANG=<path to the compiler>)
endif
endif
export PDLANG_BIN CC SR FRAMES
export PATH := $(TESTS)/checks:$(PATH)

VPATH := $(TESTS)/patches

CASES := $(sort $(wildcard $(TESTS)/cases/*.mk))
ROWS := $(shell python3 $(TESTS)/tools/cases.py --rows $(CASES))
GOLDENS := $(shell python3 $(TESTS)/tools/cases.py --goldens $(CASES))

.PHONY: check golden golden-check validate $(ROWS)
.SILENT: $(ROWS)
.DELETE_ON_ERROR:

check: $(ROWS)
	@python3 $(TESTS)/tools/report.py results $(CASES)

golden: $(GOLDENS)

golden-check: $(GOLDENS:.out=.verify)
	@echo "golden-check: $(words $(GOLDENS)) goldens rendered twice, identical"

validate:
	@python3 $(TESTS)/tools/validate.py $(TESTS)/deviations.tsv $(TESTS)/checks $(CASES)

# make try ROW=<row> CHECK="<check> [args]" [REF=<file>]: run one check on one row and print the result,
# without touching results/. REF defaults to the row's libpd golden; any .out file works (another mode's
# output, an hvcc golden). (Not GOLDEN: tests/Makefile's GOLDEN is the goldens' directory.)
PATCH = $(patsubst %-hvcc,%,$(patsubst %-libpd,%,$(patsubst %-pdlang,%,$(ROW))))
REF ?= golden/libpd/$(PATCH).out
.PHONY: try
try: $(ROW).out $(REF)
	@RESULTS=- $(firstword $(CHECK)) $(ROW) $^ $(wordlist 2,99,$(CHECK))

$(ROWS): | results
results:
	@mkdir -p $@

# pdlang side: compile in the mode the name ends with, link with the suite's host, render.
host.o: $(TESTS)/host.c $(TESTS)/input.h
	$(CC) -O2 -Wall -c $< -o $@

%-pdlang.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh pdlang $< $@
%-libpd.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh libpd $< $@
%-hvcc.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh hvcc $< $@

# Goldens: vanilla Pd through libpd.
libpd_render: $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@

# The oracle binary is rebuilt with the build directory, so it is order-only: a golden depends on what decides its
# content (the patch, libpd and the oracle's source), and survives make clean. Each golden is rendered twice when it
# is made and kept only if both renders are byte for byte equal (audio and trace); otherwise neither file is left.
golden/libpd/%.out: %.pd $(LIBPD)/lib/libpd.a $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h | libpd_render
	@mkdir -p $(dir $@)
	@./libpd_render $< $@ $(@:.out=.trace) $(SR) $(FRAMES)
	@./libpd_render $< $(@:.out=.out2) $(@:.out=.trace2) $(SR) $(FRAMES)
	@if ! cmp -s $@ $(@:.out=.out2); then echo "golden: $@: audio differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@if ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then echo "golden: $(@:.out=.trace): trace differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@rm -f $(@:.out=.out2) $(@:.out=.trace2)

# A manual re-check of every existing golden (e.g. after a CI image change): a second render, compared byte for byte
# (audio and trace). Never a file, so always run.
golden/libpd/%.verify: golden/libpd/%.out %.pd | libpd_render
	@./libpd_render $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) $(FRAMES)
	@cmp -s $< $(@:.verify=.out2) || { echo "golden-check: $<: audio differs on a second render"; exit 1; }
	@cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || { echo "golden-check: $(<:.out=.trace): trace differs on a second render"; exit 1; }

# Each row's own output is a prerequisite besides the golden its rule names. make's $^ lists the golden first
# (the prerequisites of the rule with the recipe come first); the checks put <row>.out first (checks/_dsp.py args).
$(foreach r,$(ROWS),$(eval $(r): $(r).out))
include $(CASES)
