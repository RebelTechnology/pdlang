# Build rules of the test suite, run by tests/Makefile inside the build directory.
# The rows (one rule per patch and mode) are in cases.mk.

PDLANG ?= pdlang
LIBPD ?= /opt/libpd
CC ?= cc
SR ?= 48000
FRAMES ?= 4096

PDLANG_BIN := $(shell command -v $(PDLANG))
ifneq ($(filter check golden golden-check try,$(MAKECMDGOALS)),)
ifeq ($(PDLANG_BIN),)
$(error pdlang not found: set PDLANG=<path to the compiler>)
endif
endif
export PDLANG_BIN CC SR FRAMES
export PATH := $(TESTS)/checks:$(PATH)

VPATH := $(TESTS)/patches

CASES := $(TESTS)/cases.mk
ROWS := $(shell sed -n 's/^\([^#[:space:]][^:[:space:]]*\):.*/\1/p' $(CASES))
GOLDENS := $(sort $(filter golden/%,$(shell sed -n 's/^[^#[:space:]][^:]*:\(.*\)/\1/p' $(CASES))))

.PHONY: check golden golden-check validate $(ROWS)
.SILENT: $(ROWS)
.DELETE_ON_ERROR:

check: $(ROWS)
	@python3 $(TESTS)/tools/report.py $(CASES) results

golden: $(GOLDENS)

golden-check: $(GOLDENS:.out=.verify)
	@echo "golden-check: $(words $(GOLDENS)) goldens rendered twice, identical"

validate:
	@python3 $(TESTS)/tools/validate.py $(CASES) $(TESTS)/deviations.tsv $(TESTS)/checks

# make try ROW=<row> CHECK="<check> [args]" [GOLDEN=<file>]: run one check on one row and print the result,
# without touching results/. GOLDEN defaults to the row's libpd golden; any .out file works (another mode's
# output, an hvcc golden).
PATCH = $(patsubst %-hvcc,%,$(patsubst %-libpd,%,$(patsubst %-pdlang,%,$(ROW))))
GOLDEN ?= golden/libpd/$(PATCH).out
.PHONY: try
try: $(ROW).out $(GOLDEN)
	@RESULTS=- $(firstword $(CHECK)) $(ROW) $^ $(wordlist 2,99,$(CHECK))

$(ROWS): | results
results:
	@mkdir -p $@

# pdlang side: compile in the mode the name ends with, link with the suite's host, render.
host.o: $(TESTS)/host.c
	$(CC) -O2 -Wall -c $< -o $@

%-pdlang.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh pdlang $< $@
%-libpd.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh libpd $< $@
%-hvcc.out: %.pd $(PDLANG_BIN) host.o
	@sh $(TESTS)/tools/render.sh hvcc $< $@

# Goldens: vanilla Pd through libpd.
libpd_render: $(TESTS)/oracle/libpd_render.c $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@

golden/libpd/%.out: %.pd libpd_render
	@mkdir -p $(dir $@)
	@./libpd_render $< $@ $(@:.out=.trace) $(SR) $(FRAMES)

# A second render of a golden, compared byte for byte (audio and trace). Never a file, so always run.
golden/libpd/%.verify: golden/libpd/%.out %.pd libpd_render
	@./libpd_render $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) $(FRAMES)
	@cmp -s $< $(@:.verify=.out2) || { echo "golden-check: $<: audio differs on a second render"; exit 1; }
	@cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || { echo "golden-check: $(<:.out=.trace): trace differs on a second render"; exit 1; }

include $(CASES)
