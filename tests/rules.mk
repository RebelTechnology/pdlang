# Build rules of the test suite, run by tests/Makefile inside the build directory.
# The rows are in cases/*.mk.

PDLANG ?= pdlang
LIBPD ?= /opt/libpd
CC ?= cc
SR ?= 48000
# 1.003 s at 48 kHz, as tests/tools/plibpd.py renders: 20 periods of a [metro 50], and silence after tests/input.h's
# 4096 input frames.
FRAMES ?= 48128

# The suite's inputs (tests/Makefile, tests/README.md "Running another repository's rows"): the row files' folder, the
# patches' folder (one folder per family), the deviations file, the check scripts' folder, and the root the arguments'
# relative paths (EXT_PATH, ORACLE_C, ORACLE_INC) are relative to. A run that sets them runs the rows they hold and
# only those; the default is this tree's suite. Absolute paths (the rules run in the build folder). PATCHES_DIR and
# ROOT_DIR are exported for tools/cases.py (patches_dir, root_dir) and tools/render.sh.
CASES_DIR ?= $(TESTS)/cases
PATCHES_DIR ?= $(TESTS)/patches
DEVIATIONS ?= $(TESTS)/deviations.tsv
CHECKS_DIR ?= $(TESTS)/checks
ROOT_DIR ?= $(abspath $(TESTS)/..)
export PATCHES_DIR ROOT_DIR

PDLANG_BIN := $(shell command -v $(PDLANG))
# Only the goals that compile a row need the compiler: a golden is rendered by libpd's or hvcc's own build.
ifneq ($(filter check try,$(MAKECMDGOALS)),)
ifeq ($(PDLANG_BIN),)
$(error pdlang not found: set PDLANG=<path to the compiler>)
endif
endif
export PDLANG_BIN CC SR FRAMES LIBPD
# The other targets' toolchains (the CI image's; its environment sets WASI_SDK, WASMTIME and ARM_GNU_BIN): wasm32
# linked by wasi-sdk's clang and run by wasmtime, thumbv7em linked by arm-none-eabi-gcc for the Cortex-M4 with its
# FPU (tests/tools/control_vectors.py's ARM_FLAGS), each with its own nm for tools/render.sh's import scan. ARM_M7_CC links
# an ARM_CPU=cortex-m7 row (`<row>-thumbv7em-m7`) for the Cortex-M7 with its double-precision FPU, OwlProgram's
# PLATFORM=OWL3 flags.
WASI_SDK ?= /opt/wasi-sdk
WASMTIME ?= /opt/wasmtime/wasmtime
ARM_GNU_BIN ?= /opt/arm-gnu/bin
WASM_CC := $(WASI_SDK)/bin/clang --target=wasm32-wasip1 --sysroot=$(WASI_SDK)/share/wasi-sysroot
WASM_NM := $(WASI_SDK)/bin/llvm-nm
ARM_CC := $(ARM_GNU_BIN)/arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs
ARM_M7_CC := $(ARM_GNU_BIN)/arm-none-eabi-gcc -mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=fpv5-d16 --specs=nosys.specs
ARM_NM := $(ARM_GNU_BIN)/arm-none-eabi-nm
export WASMTIME WASM_CC WASM_NM ARM_CC ARM_M7_CC ARM_NM
export PATH := $(CHECKS_DIR):$(PATH)
# A check writes its line to the file results/<row>.<check> only when RESULTS names that folder (checks/_dsp.py
# `result`; unset it prints the line): every check a rule runs writes it there, for `check`'s report. `try` and
# golden-wasm-check set RESULTS=- on their command lines, printing the line.
export RESULTS := results

# The C externals libraries the `-extlib*` rows link, extlib/<target>/libpdlang_ext.a, and the runtimes alone,
# extrt/<target>/libpdlang_extrt.a (the C externals library rows, below). They read no row, so they come before the
# rows' rules: `make extlib` (tests/Makefile) builds them with EXTLIB_ONLY=1, which skips the rest of this file (the
# row files, derived.mk, absdeps.mk and every row's rules).
EXT_DIR := $(TESTS)/../externals
EXT_SRC := $(EXT_DIR)/build.sh $(wildcard $(EXT_DIR)/extrt/*.c $(EXT_DIR)/include/*.h $(EXT_DIR)/src/pd/*.c)
EXT_LIBS := $(foreach t,native wasm32 arm,extlib/$(t)/libpdlang_ext.a)
$(EXT_LIBS): extlib/%/libpdlang_ext.a: $(EXT_SRC)
	@mkdir -p $(dir $@)
	@WASI_SDK=$(WASI_SDK) ARM_GNU_BIN=$(ARM_GNU_BIN) sh $(EXT_DIR)/build.sh $* extlib/$* > extlib/$*.log 2>&1 || \
	    { cat extlib/$*.log >&2; grep '^fail' extlib/$*/classes.txt >&2; echo "$@: externals/build.sh $* failed" >&2; \
	    rm -f $@; exit 1; }
EXT_RTS := $(foreach t,native wasm32 arm,extrt/$(t)/libpdlang_extrt.a)
$(EXT_RTS): extrt/%/libpdlang_extrt.a: $(EXT_SRC)
	@mkdir -p $(dir $@)
	@WASI_SDK=$(WASI_SDK) ARM_GNU_BIN=$(ARM_GNU_BIN) sh $(EXT_DIR)/build.sh $* extrt/$* --extrt-only \
	    > extrt/$*.log 2>&1 || { cat extrt/$*.log >&2; echo "$@: externals/build.sh $* --extrt-only failed" >&2; \
	    rm -f $@; exit 1; }

ifneq ($(EXTLIB_ONLY),1)

# The patches are in one folder per row family, $(PATCHES_DIR)/<family>/ for $(CASES_DIR)/<family>.mk
# (tools/relocate.py keeps them there, make validate checks it), plus patches/shared/ for an abstraction several
# families load (each of their folders holds a link to it). A patch's name is unique across the folders, so a row
# <patch>-<mode> finds its patch through VPATH.
VPATH := $(patsubst %/,%,$(sort $(dir $(wildcard $(PATCHES_DIR)/*/*.pd))))

CASES := $(sort $(wildcard $(CASES_DIR)/*.mk))
# A SOURCE patch (`SOURCE.<patch> := <variable>/<file.pd>` in its row file: a file outside the repository, in the
# folder an environment variable names) is linked, with every other entry of its folder, into src/<patch>/ of the
# build folder (tools/cases.py link_sources), before anything looks for it. Its paths are thus relative, src/<patch>/...,
# and a golden's key names them alike in every checkout and on every host. SOURCE_MISSING is the patches whose file is
# missing, MISSING_ROWS their rows: `check` makes none of them and records each check as a FAIL naming the variable.
SOURCE_MISSING := $(shell python3 $(TESTS)/tools/cases.py --link-sources src golden/source $(CASES))
SOURCE_LINKS := $(wildcard src/*.links)
SOURCE_PDS := $(wildcard src/*/*.pd src/*/*/*.pd)
# The two files written from the row files, derived.mk and absdeps.mk (each described where it is included, below).
# In a build folder that lacks one, make reads only these rules and the two includes, writes the files and reads
# this file again (a restart): the rest is parsed once, with both files there.
derived.mk: $(CASES) $(TESTS)/tools/cases.py $(SOURCE_LINKS) $(SOURCE_PDS)
	@python3 $(TESTS)/tools/cases.py --derived-mk $(CASES) > $@.tmp && mv $@.tmp $@
absdeps.mk: $(CASES) $(TESTS)/tools/absdeps.py $(TESTS)/tools/cases.py $(wildcard $(PATCHES_DIR)/*/*.pd \
    $(PATCHES_DIR)/*/*/*.pd) $(SOURCE_LINKS) $(SOURCE_PDS)
	@python3 $(TESTS)/tools/absdeps.py --mk $(CASES) > $@.tmp && mv $@.tmp $@
# No file makes a linked patch: an empty recipe says so, and spares make a search of the pattern rules for each one
# (about 40 ms a file).
$(if $(SOURCE_PDS),$(eval $(SOURCE_LINKS) $(SOURCE_PDS): ;))
ifneq ($(words $(wildcard derived.mk absdeps.mk)),2)
include derived.mk absdeps.mk
else
# The rows of cases/*.mk and those the suite derives from its hvcc-golden rows (tools/cases.py derived_rows): each
# `<patch>-hvcc` row judged against its patch's hvcc golden also runs as `<patch>-hvcc-wasm32` (pdlang's wasm32
# build, run under wasmtime, with the row's checks against the same golden) and `<patch>-hvcc-thumbv7em` (pdlang's
# thumbv7em build, linked, never run: the check `link`; with an ARM_CPU argument also `<patch>-hvcc-thumbv7em-m7`, the
# Cortex-M7 build, checks `link` and `decode`), and the `<row>-hb<N>`, `<row>-fmathhost`, C externals library and
# inexact (`<row>-fsingle`, `<row>-fmathowl`, `<row>-fsingleowl`) rows (below).
# derived.mk holds their rules, written from cases/*.mk (below).
ALL_ROWS := $(shell python3 $(TESTS)/tools/cases.py --rows $(CASES))
# The host blocks of the derived `<row>-hb<N>` rows (tools/cases.py host_block_rows: a unit patch called in blocks of
# N frames, the HOST_BLOCKS arguments).
HOST_BLOCKS := $(shell python3 $(TESTS)/tools/cases.py --host-blocks $(CASES))
# The suffixes of the rows' outputs, <patch>-<suffix>.out: a patch's .events file and, for a patch with an argument
# or a qualified golden, its row file are prerequisites of each. The `<row>-fmathhost` rows (tools/cases.py
# fmath_host_rows) are the row's build with -fmath=host, the `<row>-fsingle` rows (inexact_rows) with
# -fprecision=single, the `<row>-fmathowl` / `<row>-fsingleowl` rows with -fmath=host (and -fprecision=single) linked
# with the OWL map.
OUT_MODES := libpd pdlang hvcc hvcc-wasm32 hvcc-thumbv7em hvcc-thumbv7em-m7 $(foreach b,$(HOST_BLOCKS),libpd-hb$(b) pdlang-hb$(b) hvcc-hb$(b)) \
    libpd-fmathhost pdlang-fmathhost hvcc-fmathhost pdlang-extlib pdlang-extlib-wasm32 pdlang-extlib-thumbv7em \
    libpd-fsingle pdlang-fsingle libpd-fmathowl pdlang-fmathowl hvcc-fmathowl libpd-fsingleowl pdlang-fsingleowl
GOLDENS := $(shell python3 $(TESTS)/tools/cases.py --goldens $(CASES))
# An hvcc golden is golden/<base>[-sr<N>][-f<N>][-sends][-info]/<patch>.out (tools/cases.py golden_dir), base hvcc or
# hvcc-wasm32: the qualifiers are the attributes its render takes, a rate other than SR, a length other than FRAMES,
# each host send traced, the host-parameter descriptor written. A libpd golden takes the first two,
# golden/libpd[-sr<N>][-f<N>]/<patch>.out: $(call libpd_golden_of,<patch>) (derived.mk's LIBPD_GOLDEN.<patch> for a
# qualified one). $(call hvcc_goldens,<paths>) keeps the native hvcc
# goldens of <paths>; $(call hvcc_golden_of,<patch>) is the patch's native hvcc golden (derived.mk's HVCC_GOLDEN.<patch>
# for a qualified one) and $(call wasm_golden_of,<patch>) its emcc golden's path.
hvcc_goldens = $(filter-out golden/hvcc-wasm32%,$(filter golden/hvcc/% golden/hvcc-%,$(1)))
hvcc_golden_of = $(or $(HVCC_GOLDEN.$(1)),golden/hvcc/$(1).out)
libpd_golden_of = $(or $(LIBPD_GOLDEN.$(1)),golden/libpd/$(1).out)
wasm_golden_of = $(patsubst golden/hvcc%,golden/hvcc-wasm32%,$(call hvcc_golden_of,$(1)))
# The render attributes of a golden folder's name (`hvcc-f1024000-info`): $(call golden_sr,<folder>) and golden_frames
# (SR and FRAMES without the qualifier), golden_sends and golden_info (1 or empty).
golden_sr = $(or $(patsubst sr%,%,$(filter sr%,$(subst -, ,$(1)))),$(SR))
golden_frames = $(or $(patsubst f%,%,$(filter f%,$(subst -, ,$(1)))),$(FRAMES))
golden_sends = $(if $(filter sends,$(subst -, ,$(1))),1)
golden_info = $(if $(filter info,$(subst -, ,$(1))),1)
# ROWS=<patterns> (the make command line; tests/Makefile passes it on): `check` and `golden` run only the rows whose
# name matches one of the space-separated shell patterns (`*`, `?`, `[...]`; `%` reads as `*`: tools/cases.py
# matching), and their goldens; a ROWS that matches no row is an error. Without ROWS, every row. `golden-wasm-check`
# takes the hvcc goldens of SEL_GOLDENS (below), `golden-check` all of them. The rules below are defined for every
# row (ALL_ROWS), so `try` takes any row whatever ROWS is.
ifneq ($(ROWS),)
SEL_ROWS := $(shell python3 $(TESTS)/tools/cases.py --rows --match '$(ROWS)' $(CASES))
SEL_GOLDENS := $(shell python3 $(TESTS)/tools/cases.py --goldens --match '$(ROWS)' $(CASES))
ifneq ($(filter check golden,$(MAKECMDGOALS)),)
ifeq ($(SEL_ROWS),)
$(error ROWS='$(ROWS)' matches no row of cases/*.mk)
endif
endif
else
SEL_ROWS := $(ALL_ROWS)
SEL_GOLDENS := $(GOLDENS)
endif
# The patches the rows name, and $(call family_patches,<family>): those whose file is in patches/<family>/.
ROW_PATCHES := $(sort $(foreach m,libpd pdlang hvcc,$(patsubst %-$(m),%,$(filter %-$(m),$(ALL_ROWS)))))
family_patches = $(filter $(ROW_PATCHES),$(basename $(notdir $(wildcard $(PATCHES_DIR)/$(1)/*.pd))))
# $(call patch_family,<patch>): the family whose folder holds the patch, or whose row file names a SOURCE patch
# (derived.mk's SOURCE_FAMILY.<patch>).
patch_family = $(or $(SOURCE_FAMILY.$(1)),$(notdir $(patsubst %/,%,$(dir $(firstword $(wildcard $(PATCHES_DIR)/*/$(1).pd))))))
MISSING_ROWS := $(if $(SOURCE_MISSING),$(shell python3 $(TESTS)/tools/cases.py --missing-rows $(CASES)))

.PHONY: check golden golden-check golden-wasm-check golden-prune validate $(ALL_ROWS)
.SILENT: $(ALL_ROWS)
.DELETE_ON_ERROR:

check: $(filter-out $(MISSING_ROWS),$(SEL_ROWS))
	$(gc_report)
	$(if $(MISSING_ROWS),@python3 $(TESTS)/tools/cases.py --missing-results results $(if $(ROWS),--match '$(ROWS)') $(CASES))
	@python3 $(TESTS)/tools/report.py results $(if $(ROWS),--match '$(ROWS)') $(CASES)

golden: $(SEL_GOLDENS)

golden-check: $(SEL_GOLDENS:.out=.verify)
	@echo "golden-check: $(words $(SEL_GOLDENS)) goldens rendered twice, identical"

validate:
	@python3 $(TESTS)/tools/validate.py $(DEVIATIONS) $(CHECKS_DIR) $(CASES)

# make try ROW=<row> CHECK="<check> [args]" [REF=<file>]: run one check on one row and print the result,
# without touching results/. REF defaults to the row's libpd golden; any .out file works (another mode's
# output, an hvcc golden). (Not GOLDEN: tests/Makefile's GOLDEN is the goldens' directory.)
PATCH = $(patsubst %-hvcc,%,$(patsubst %-libpd,%,$(patsubst %-pdlang,%,$(patsubst %-extlib,%,$(patsubst %-wasm32,%,$(patsubst \
    %-thumbv7em,%,$(patsubst %-thumbv7em-m7,%,$(patsubst %-fmathhost,%,$(patsubst %-fsingle,%,$(patsubst \
    %-fmathowl,%,$(patsubst %-fsingleowl,%,$(firstword $(subst -hb, ,$(ROW))))))))))))))
REF ?= $(if $(ORACLE_C.$(PATCH)),golden/libpd-c/$(PATCH).out,$(call libpd_golden_of,$(PATCH)))
.PHONY: try
try: $(ROW).out $(REF)
	@RESULTS=- $(firstword $(CHECK)) $(ROW) $^ $(wordlist 2,99,$(CHECK))

$(ALL_ROWS): | results
results:
	@mkdir -p $@

# Each row's own output is a prerequisite besides the golden its rule names. make's $^ lists the golden first
# (the prerequisites of the rule with the recipe come first); the checks put <row>.out first (checks/_dsp.py args).
# The row files also set the patches' arguments (tools/cases.py ARGS: RECEIVE_ALL.<patch>, EXT_PATH.<patch>, ...).
$(foreach r,$(ALL_ROWS),$(eval $(r): $(r).out))
include $(CASES)
# The derived rows' rules, written from cases/*.mk, and the patches' generated variables (tools/cases.py make_vars):
# HVCC_GOLDEN.<patch>, LIBPD_GOLDEN.<patch>, SR.<patch>, FRAMES.<patch>, HOST_SENDS.<patch>, PARAM_INFO.<patch> from
# the qualifiers of a patch's golden, SOURCE_FAMILY.<patch>, and ARG_PATCHES; make remakes this file when a row file changes and restarts. Its rule is at
# the top, with absdeps.mk's.
include derived.mk
# $(call fma_of,<patch>): hvcc's fma facts of the patch, golden/hvcc/<patch>.fma, for a patch of FMA_PATCHES (the
# `fma` check, below); empty for any other. It takes the prerequisites the patch's hvcc golden takes from the copy it
# reads (tap.py, sound files) and from the abstractions it loads: inputs of hvcc's C, as they are of the golden's.
fma_of = $(if $(filter $(1),$(FMA_PATCHES)),golden/hvcc/$(1).fma)
# Every patch's fma facts (golden-prune).
FMA_FACTS := $(FMA_PATCHES:%=golden/hvcc/%.fma)
# A patch with an argument or a qualified golden (ARG_PATCHES): its row file decides how its rows render, so the file
# is a prerequisite of each of its rows' outputs.
$(foreach p,$(ARG_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): \
    $(CASES_DIR)/$(call patch_family,$(p)).mk))

# The SOURCE patches (at the top): make finds <patch>.pd in src/<patch>/ alone, so no other file linked there answers
# to a row's name. A patch's outputs are made again when its links change (src/<patch>.links: another folder, a file
# added to it), its goldens when the argument's value does (golden/source/<patch>.args, in the goldens' folder as
# oracle_c_stamp is, and like it left out of the golden's key, gc_files). A patch whose file is missing has a rule that
# fails with src/<patch>.links' text, for a goal other than `check` that needs it (`try`, `golden`, `golden-key`).
SOURCE_PATCHES := $(patsubst SOURCE.%,%,$(filter SOURCE.%,$(.VARIABLES)))
$(foreach p,$(filter-out $(SOURCE_MISSING),$(SOURCE_PATCHES)),$(eval vpath $(p).pd src/$(p)))
$(foreach p,$(SOURCE_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): src/$(p).links))
$(foreach p,$(SOURCE_PATCHES),$(eval $(call libpd_golden_of,$(p)) $(call hvcc_golden_of,$(p)) $(call wasm_golden_of,$(p)) \
    $(call fma_of,$(p)) golden/libpd-gui/$(p).out golden/libpd-midi/$(p).out golden/libpd-c/$(p).out \
    $(foreach b,$(HOST_BLOCKS),golden/libpd-hb$(b)/$(p).out golden/libpd-hb$(b)-in/$(p).out): golden/source/$(p).args))
$(SOURCE_MISSING:%=%.pd):
	@sed 's/^/$@: /' src/$(basename $@).links >&2; exit 1

# Tapped patches: the rows of cases/sigexpr.mk (the patches in patches/sigexpr/) print snapshot~ samples and have no
# dac~, so pdlang and the goldens (libpd's and hvcc's) all render a copy, tap/<patch>.pd, that tools/tap.py gives a dac~ on every
# outlet of every top-level expr~ / fexpr~ (it changes no print): the audio checks then see each expr~ output on every
# sample. The abstractions in patches/sigexpr/ (the files no row names) are copied beside the copies (pdlang and Pd
# look for an abstraction in the patch's own folder). patch_pd is the file a render reads: the tapped copy, the
# sound-file copy (below), else the patch ($<).
TAPPED := $(call family_patches,sigexpr)
TAP_ABS := $(addprefix tap/,$(filter-out $(addsuffix .pd,$(ROW_PATCHES)),$(notdir \
    $(wildcard $(PATCHES_DIR)/sigexpr/*.pd))))
patch_pd = $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$<))
$(TAP_ABS): tap/%: %
	@mkdir -p tap
	@cp $< $@
$(TAPPED:%=tap/%.pd): tap/%.pd: %.pd $(TESTS)/tools/tap.py $(TAP_ABS)
	@python3 $(TESTS)/tools/tap.py $< $@ > /dev/null
$(foreach p,$(TAPPED),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): tap/$(p).pd))
# A golden, libpd's or hvcc's, depends on the patch, tap.py and the abstractions, not on the copy (order-only), so it
# survives make clean.
$(foreach p,$(TAPPED),$(eval $(call libpd_golden_of,$(p)) $(call hvcc_golden_of,$(p)) $(call wasm_golden_of,$(p)) \
    $(call fma_of,$(p)) $(foreach b,$(HOST_BLOCKS),golden/libpd-hb$(b)/$(p).out golden/libpd-hb$(b)-in/$(p).out): $(TESTS)/tools/tap.py \
    $(TAP_ABS:tap/%=%) | tap/$(p).pd))
$(foreach p,$(TAPPED),$(eval $(patsubst %.out,%.verify,$(call libpd_golden_of,$(p)) $(call hvcc_golden_of,$(p))) \
    hvcc-wasm32/$(p).verify: | tap/$(p).pd))

# Sound-file patches: the rows of cases/soundfiler.mk (the patches in patches/soundfiler/) read `../snd/<file>`,
# sound files that tools/gen_sounds.py writes from formulas at build time into snd/ (none is committed). Both sides
# render a copy,
# sf/<patch>.pd, so snd/ is the folder beside the copy's and a relative name finds it as in Pd; tools/render.sh
# points the reference pdlang_host_load at the copy's folder. snd/.made stamps the sounds.
SOUNDED := $(call family_patches,soundfiler)
snd/.made: $(TESTS)/tools/gen_sounds.py
	@python3 $< snd > /dev/null
	@touch $@
$(SOUNDED:%=sf/%.pd): sf/%.pd: %.pd
	@mkdir -p sf
	@cp $< $@
$(foreach p,$(SOUNDED),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): sf/$(p).pd snd/.made))
# A golden depends on the patch, gen_sounds.py and the oracle, not on the copy or the sounds (order-only), so it
# survives make clean.
$(foreach p,$(SOUNDED),$(eval $(call libpd_golden_of,$(p)) $(call hvcc_golden_of,$(p)) $(call wasm_golden_of,$(p)) \
    $(call fma_of,$(p)) $(foreach b,$(HOST_BLOCKS),golden/libpd-hb$(b)/$(p).out golden/libpd-hb$(b)-in/$(p).out): \
    $(TESTS)/tools/gen_sounds.py | sf/$(p).pd snd/.made))
$(foreach p,$(SOUNDED),$(eval $(patsubst %.out,%.verify,$(call libpd_golden_of,$(p))): | sf/$(p).pd snd/.made))

# Host events: a patch's optional patches/<family>/<patch>.events (tests/events.h) is read by both renderers, so it
# is a prerequisite of the patch's golden and of each of its rows' outputs. patch_events is the file a render passes
# (empty for a patch without one).
EVENTS := $(wildcard $(PATCHES_DIR)/*/*.events)
patch_events = $(wildcard $(PATCHES_DIR)/*/$*.events)
$(foreach e,$(EVENTS),$(eval $(call libpd_golden_of,$(basename $(notdir $(e)))) $(call hvcc_golden_of,$(basename \
    $(notdir $(e)))) $(call wasm_golden_of,$(basename $(notdir $(e)))) \
    golden/libpd-gui/$(basename $(notdir $(e))).out golden/libpd-midi/$(basename $(notdir $(e))).out \
    golden/libpd-c/$(basename $(notdir $(e))).out $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# The patches' arguments (tools/cases.py ARGS), each a line `<NAME>.<patch> := <value>` of the patch's row file,
# written only where the patch deviates from the default; each is a prerequisite of the patch's rows' outputs through
# ARG_PATCHES (above).
# - RECEIVE_ALL.<patch> := 1: a patch without host events whose plain receives the build must still expose (a receive
#   that otherwise keeps a box off the run-time queue); render.sh then builds it with --host-receive-all, as a patch
#   with events. Only pdlang's side reads it, not the golden. patch_receive_all is 1 for such a patch (empty
#   otherwise).
# - EXT_PATH.<patch> := <folder>: a patch whose classes come from descriptors pdlang does not build in (a class with no
#   built-in descriptor, byogain~ in patches/extpath/), the descriptor folder relative to ROOT_DIR; render.sh then
#   builds it with --ext-path=$(ROOT_DIR)/<that folder>. Only pdlang's side reads it (libpd carries the class itself,
#   or an ORACLE_C argument links it into the oracle, below). patch_ext_path is the folder for such a patch (empty
#   otherwise).
# - HOST_ATOMS.<patch> := float: a libpd / pdlang patch whose receivers take floats only (and a bang only as an
#   `@hv_event` receiver); render.sh then builds it with --host-atoms=float. patch_host_atoms is `float` for such a
#   patch (empty otherwise: the default, all).
# - HOST_PENDING.<patch> := <K>: a patch whose rows bound the pending host messages; render.sh then builds it with
#   --max-host-pending=<K>, in every mode. patch_host_pending is K for such a patch (empty otherwise: 256).
# - HOST_MAX_ATOMS.<patch> := <N>: a patch whose host messages hold up to N atoms; render.sh then builds it with
#   --max-host-atoms=<N>, in every mode. patch_host_max_atoms is N for such a patch (empty otherwise: 4).
# - WERROR.<patch> := <warning>...: a patch whose rows build with -Werror=<warning> for each (a docs/CLI.md "Warnings"
#   name: dropped-box, ...), so a warned box is an error. patch_werror is the names for such a patch (empty otherwise).
# - COMPILE_ONLY.<patch> := 1: a patch whose rows judge only the compile (`compiles`, `refused`): render.sh stops after
#   it and its .log, linking and running nothing. patch_compile_only is 1 for such a patch (empty otherwise).
# - HOST_MULT.<patch> := <K>: a patch whose rows build with --host-block-multiple=<K> (docs/CLI.md), in every mode and
#   on every target: the host's 64-frame calls (a host-block row's N) keep the promise. patch_host_mult is K for such
#   a patch (empty otherwise: 1, no promise).
# - HOST_HEAP.<patch> := <B>: a patch with C externals whose rows' host places the ctx's blocks and gives
#   pdlang_init_blocks a C externals heap of B bytes (host.c --heap B), on every target, in place of pdlang_init's
#   pdlang_heap_size(). A host argument, never a build flag: the object and the golden are the same.
#   patch_host_heap is B for such a patch (empty otherwise: the flat init).
# RECEIVE_ALL, WERROR, COMPILE_ONLY and HOST_MULT (tools/cases.py FAMILY_ARGS) may also be written for the row file's
# own family, `<NAME>.<family> := <value>` (cases/vanilla.mk: every patch of patches/vanilla/), a patch's own value
# first: $(call family_arg,<NAME>) is the value for the patch of the rule ($*).
family_arg = $(or $($(1).$*),$($(1).$(call patch_family,$*)))
patch_receive_all = $(call family_arg,RECEIVE_ALL)
patch_werror = $(strip $(call family_arg,WERROR))
patch_host_mult = $(strip $(call family_arg,HOST_MULT))
patch_compile_only = $(call family_arg,COMPILE_ONLY)
patch_ext_path = $(strip $(EXT_PATH.$*))
patch_host_atoms = $(strip $(HOST_ATOMS.$*))
patch_host_pending = $(strip $(HOST_PENDING.$*))
patch_host_max_atoms = $(strip $(HOST_MAX_ATOMS.$*))
patch_host_heap = $(strip $(HOST_HEAP.$*))
# - HOST_SEND.<patch> := <name>[,<name>...]: a libpd / pdlang patch whose plain sends of those names also go to the
#   host; render.sh builds it with --host-send=<names> and traces each host send (host.c --sends), and its libpd
#   golden is rendered with libpd_render_hostsend --sends <names> (below: the names bound, while the patch loads too,
#   each message to them a trace line in host.c's form). patch_host_send is the names for such a patch (empty otherwise). The names decide the golden's
#   trace, so the patch's row file is a prerequisite of its libpd golden (and its cache key).
patch_host_send = $(strip $(HOST_SEND.$*))
HOST_SEND_PATCHES := $(patsubst HOST_SEND.%,%,$(filter HOST_SEND.%,$(.VARIABLES)))
$(foreach p,$(HOST_SEND_PATCHES),$(eval golden/libpd/$(p).out golden/libpd-gui/$(p).out golden/libpd-midi/$(p).out \
    golden/libpd-c/$(p).out: $(CASES_DIR)/$(call patch_family,$(p)).mk))
libpd_sends = $(if $(patch_host_send),--sends $(patch_host_send))
# - HOST_GUI.<patch> := 1: a libpd / pdlang patch built with -fhost-gui (docs/DESIGN-host-gui.md): render.sh builds it
#   with the flag and links host-gui.o (tests/host.c built with -DHOST_GUI: the box table read, the `.gui` events
#   performed, each displayed value a trace line), and its rows are judged against golden/libpd-gui/<patch>.out, the
#   GUI oracle's render (oracle/libpd_gui.c, below). The patch's optional patches/<family>/<patch>.gui
#   (tests/gui_events.h) holds the user actions both sides perform; patch_gui is that file (empty for none), and
#   patch_host_gui 1 for such a patch (empty otherwise). A build without the argument links host.o, which names no
#   GUI entry point.
patch_host_gui = $(strip $(HOST_GUI.$*))
patch_gui = $(wildcard $(PATCHES_DIR)/*/$*.gui)
HOST_GUI_PATCHES := $(patsubst HOST_GUI.%,%,$(filter HOST_GUI.%,$(.VARIABLES)))
GUI_FILES := $(wildcard $(PATCHES_DIR)/*/*.gui)
$(foreach p,$(HOST_GUI_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): host-gui.o \
    $(wildcard $(PATCHES_DIR)/*/$(p).gui)))
$(foreach g,$(GUI_FILES),$(eval golden/libpd-gui/$(basename $(notdir $(g))).out: $(g)))
libpd_gui_file = $(if $(patch_gui),--gui $(patch_gui))
# - HOST_MIDI.<patch> := 1: a libpd / pdlang patch with MIDI output objects (noteout, ctlout, bendout, pgmout,
#   touchout, polytouchout, midiout): render.sh runs its rows' host with --sends, so each MIDI message, a host send of
#   the hvcc abstraction the pd modes lower the class through, is a trace line, and the rows are judged against
#   golden/libpd-midi/<patch>.out, the MIDI oracle's render (oracle/libpd_midi.c, below: libpd's MIDI output hooks
#   print each message as that line). patch_host_midi is 1 for such a patch (empty otherwise).
patch_host_midi = $(strip $(HOST_MIDI.$*))
# - ORACLE_C.<patch> := <setup>=<source.c> ...: a libpd / pdlang patch whose classes come from C libpd does not carry
#   (an externals library's classes, from another repository: tests/README.md "Running another repository's rows"),
#   each source relative to ROOT_DIR. Its rows are judged against golden/libpd-c/<patch>.out, the linked-C oracle's
#   render (oracle/libpd_c.c, below: the sources compiled and linked into libpd_render.c's driver, each setup called
#   before the patch opens). render.sh links the same source for each of those setups the patch's build imports (a
#   class pdlang hosts through its externals runtime), before it looks in externals/src/. ORACLE_INC.<patch or
#   family> := <folder>...: the include folders, relative to ROOT_DIR, of both sides' builds of the sources.
#   ORACLE_SHARED.<patch> := <source.c>...: the library's shared sources (helpers several classes call, defining no
#   setup: a manifest's `shared` lines, ELSE's random.c), relative to ROOT_DIR, for a patch with an ORACLE_C argument
#   whose classes call them: each compiled once into the oracle, into render.sh's native link of the patch's classes
#   and into its EXT_LIB library (build.sh --shared); a patch's own argument only, so no other golden's key holds them.
#   ORACLE_ONLY.<patch> := <source.c>...: sources, relative to ROOT_DIR, compiled into the oracle alone, as the shared
#   ones, never into pdlang's builds: the oracle's stand-in for what pdlang's externals runtime gives the classes.
#   ELSE's clock0.c, a `time` that reads 0, is one: pdlang's builds compile a class with -Dtime=pdlang_ext_time (the
#   runtime's clock, reading 0; render.sh, externals/build.sh), so the same file in them would define a second
#   pdlang_ext_time beside the runtime's, a duplicate symbol at the link; the oracle's link takes it in place of the C
#   library's `time`.
#   $(call oracle_c_items,<patch>) is the argument's words, oracle_c_setups the setups, oracle_c_srcs the absolute
#   sources, oracle_c_shared the absolute shared sources, oracle_c_inc the absolute include folders, oracle_c_files
#   every file the build reads (the sources, the shared and oracle-only sources and the headers in the include folders
#   and up to two folders below them, `#include <common/api.h>`: the golden's key).
ORACLE_C_PATCHES := $(patsubst ORACLE_C.%,%,$(filter ORACLE_C.%,$(.VARIABLES)))
oracle_c_items = $(strip $(ORACLE_C.$(1)))
oracle_c_setups = $(foreach i,$(call oracle_c_items,$(1)),$(firstword $(subst =, ,$(i))))
oracle_c_srcs = $(foreach i,$(call oracle_c_items,$(1)),$(ROOT_DIR)/$(word 2,$(subst =, ,$(i))))
oracle_c_inc = $(addprefix $(ROOT_DIR)/,$(strip $(or $(ORACLE_INC.$(1)),$(ORACLE_INC.$(call patch_family,$(1))))))
oracle_c_shared = $(addprefix $(ROOT_DIR)/,$(strip $(ORACLE_SHARED.$(1))))
oracle_c_files = $(call oracle_c_srcs,$(1)) $(call oracle_c_shared,$(1)) \
    $(addprefix $(ROOT_DIR)/,$(strip $(ORACLE_ONLY.$(1)))) $(foreach d,$(call oracle_c_inc,$(1)), \
    $(wildcard $(d)/*.h $(d)/*/*.h $(d)/*/*/*.h))
# The argument values themselves are an input too: a value that adds a file older than what is built from it, or
# drops one, leaves every file newer than its prerequisites. So each ORACLE_C patch has a stamp,
# golden/libpd-c/<patch>.args (oracle_c_stamp; in the goldens' folder, so builds sharing it agree), one line of its
# values (oracle_c_args: ORACLE_C, ORACLE_SHARED, the ORACLE_INC folders it uses, ORACLE_ONLY), written while this
# file is read, and only when the line differs from the stamp's: a normal prerequisite of the oracle, the extlib-c
# libraries, the rows' outputs and the golden, it rebuilds them when the values change and nothing when they do not.
# It is left out of the golden's key (gc_files), which names the files the values name already.
oracle_c_args = C:$(call oracle_c_items,$(1));SHARED:$(strip $(ORACLE_SHARED.$(1)));INC:$(strip \
    $(or $(ORACLE_INC.$(1)),$(ORACLE_INC.$(call patch_family,$(1)))));ONLY:$(strip $(ORACLE_ONLY.$(1)))
oracle_c_stamp = golden/libpd-c/$(1).args
# $(call str_ne,<a>,<b>): non-empty when the strings differ
str_ne = $(subst x$(1),,x$(2))$(subst x$(2),,x$(1))
ORACLE_C_STALE := $(foreach p,$(ORACLE_C_PATCHES),$(if $(call str_ne,$(file <$(call oracle_c_stamp,$(p))),$(call \
    oracle_c_args,$(p))),$(p)))
$(if $(ORACLE_C_STALE),$(shell mkdir -p golden/libpd-c)$(foreach p,$(ORACLE_C_STALE),$(file \
    >$(call oracle_c_stamp,$(p)),$(call oracle_c_args,$(p)))))
# render.sh's view of them: `<setup>=<absolute source>` words, the absolute shared sources and include folders.
patch_oracle_c = $(foreach i,$(call oracle_c_items,$*),$(firstword $(subst =, ,$(i)))=$(ROOT_DIR)/$(word 2,$(subst \
    =, ,$(i))))
patch_oracle_shared = $(call oracle_c_shared,$*)
patch_oracle_inc = $(call oracle_c_inc,$*)
# The C-external inputs a row's build reads are prerequisites of each of its outputs, so a row renders again when one
# changes: every descriptor (`*.desc`) of a patch's EXT_PATH folders, and oracle_c_files for a patch with an ORACLE_C
# argument (the sources render.sh links, its shared sources and the headers of its include folders) with its stamp
# (above). Rows only: no golden takes them here (a libpd-c golden's key holds oracle_c_files already, below).
EXT_PATH_PATCHES := $(patsubst EXT_PATH.%,%,$(filter EXT_PATH.%,$(.VARIABLES)))
$(foreach p,$(EXT_PATH_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): \
    $(wildcard $(foreach d,$(strip $(EXT_PATH.$(p))),$(ROOT_DIR)/$(d)/*.desc))))
$(foreach p,$(ORACLE_C_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): $(call oracle_c_files,$(p)) \
    $(call oracle_c_stamp,$(p))))

# The attributes of a golden's render, its folder's qualifiers (hvcc_goldens above): every render of the patch,
# its golden's and its rows' outputs alike, takes them, the golden's from its folder name (the libpd and hvcc golden
# rules below) and the rows' from the generated variables derived.mk holds for the patch. patch_sr and patch_frames are the
# rate and the length a row of the patch renders, patch_host_sends and patch_param_info 1 or empty.
# - -sr<N>: a patch whose checks need a sample rate other than SR (its timing is bound to the rate: p165k_sr's table
#   of 441 points is 10 ms at 44.1 kHz), FRAMES frames at that rate.
# - -f<N>: a patch whose checks need a render longer than FRAMES (a print that comes later: hvcc's test-metro.pd, run
#   by hvcc's own test for 100 blocks of 1024 frames), N frames.
# - -sends: a patch whose host sends its checks judge (a MIDI output object, an `s NAME @hv_param`: patches/hvmidi/):
#   both its hvcc golden's render (oracle/hvcc_render.sh, hvcc's send hook) and its rows' (render.sh,
#   pdlang_host_send) write each host send as a trace line.
# - -info: a patch whose host-parameter descriptor a `param-info` check judges (patches/hvparam/): its hvcc golden's
#   renders (oracle/hvcc_render.sh) also write hvcc's descriptor, <golden>.info, and its rows' renders (render.sh)
#   pdlang's, <row>.info (the module's pdlang_param_info, native and wasm32) and <row>.devinfo (`pdlang dev
#   param-info`).
# A libpd golden takes the first two (make validate), and a patch's goldens all take the same ones.
patch_sr = $(or $(SR.$*),$(SR))
patch_frames = $(or $(FRAMES.$*),$(FRAMES))
patch_host_sends = $(HOST_SENDS.$*)
patch_param_info = $(PARAM_INFO.$*)

# hvcc goldens: a -hvcc row whose prerequisite is its patch's hvcc golden (golden/hvcc<qualifiers>/<patch>.out) is
# judged against mainline hvcc's own C (the hvcc oracle below) instead of the libpd golden. Its patch is then built
# with --host-receive-all, as every hvcc parity run builds; a -hvcc row against the libpd golden keeps
# the build it had. patch_hvcc_ref is 1 for such a patch (empty otherwise). The switch is read from the patch's row
# file, so the row's output depends on it.
HVCC_REF := $(patsubst %.out,%,$(notdir $(call hvcc_goldens,$(GOLDENS))))
patch_hvcc_ref = $(if $(filter $*,$(HVCC_REF)),1)
$(foreach p,$(HVCC_REF),$(eval $(p)-hvcc.out $(p)-hvcc-wasm32.out $(p)-hvcc-thumbv7em.out \
    $(p)-hvcc-thumbv7em-m7.out $(p)-hvcc-fmathhost.out: \
    $(CASES_DIR)/$(call patch_family,$(p)).mk))

# pdlang side: compile in the mode the name ends with, link with the suite's host (built for the row's target),
# render (tools/render.sh; a thumbv7em build is linked only).
HOST_SRC := $(TESTS)/host.c $(TESTS)/input.h $(TESTS)/events.h
host.o: $(HOST_SRC)
	$(CC) -O2 -Wall -c $< -o $@
host-wasm32.o: $(HOST_SRC)
	$(WASM_CC) -O2 -Wall -c $< -o $@
host-thumbv7em.o: $(HOST_SRC)
	$(ARM_CC) -O2 -Wall -c $< -o $@
host-thumbv7em-m7.o: $(HOST_SRC)
	$(ARM_M7_CC) -O2 -Wall -c $< -o $@
# The host of a HOST_GUI patch's rows (native only): host.c with its -fhost-gui part.
host-gui.o: $(HOST_SRC) $(TESTS)/gui_events.h
	$(CC) -O2 -Wall -DHOST_GUI -c $< -o $@

# render_env: tools/render.sh's settings of the row's patch, and RENDER_TIMEOUT (`make check RENDER_TIMEOUT=<s>`; empty:
# render.sh's default, 300), the wall-clock limit of each run of the compiled patch. A recipe variable only, in no
# golden's prerequisites, so no golden's cache key depends on it.
render_env = RENDER_TIMEOUT=$(RENDER_TIMEOUT) RECEIVE_ALL=$(patch_receive_all) EXT_PATH=$(patch_ext_path) \
    SR=$(patch_sr) FRAMES=$(patch_frames) HOST_SENDS=$(patch_host_sends) PARAM_INFO=$(patch_param_info) HOST_ATOMS=$(patch_host_atoms) \
    HOST_PENDING=$(patch_host_pending) HOST_MAX_ATOMS=$(patch_host_max_atoms) HOST_SEND=$(patch_host_send) \
    IR_FACTS=$(patch_ir_facts) HOST_GUI=$(patch_host_gui) GUI=$(patch_gui) WERROR='$(patch_werror)' HOST_MULT=$(patch_host_mult) \
    HOST_HEAP=$(patch_host_heap) COMPILE_ONLY=$(patch_compile_only) HOST_MIDI=$(patch_host_midi) ORACLE_C='$(patch_oracle_c)' \
    ORACLE_SHARED='$(patch_oracle_shared)' ORACLE_INC='$(patch_oracle_inc)'
# The `fma` check (tests/checks/fma, _fma.py): a patch whose rows have it (FMA_PATCHES, derived.mk) has render.sh write
# each build's IR at -O0 and -O2 (IR_FACTS), and its rows wait for hvcc's facts of its C, golden/hvcc/<patch>.fma:
# the `__hv_fma_f` count and the dead-chain analysis of tests/oracle/hvcc_gen.py's C, in hvccfma/<patch>/ (one hvcc
# run, nothing rendered; deterministic, as it names no hvcc object id). Its rule is after the hvcc goldens' (it
# depends on hvcc's files as they do, and is kept in the golden cache as they are).
patch_ir_facts = $(if $(filter $*,$(FMA_PATCHES)),1)
$(foreach p,$(FMA_PATCHES),$(eval $(p)-hvcc $(p)-hvcc-wasm32 $(p)-hvcc-thumbv7em: | golden/hvcc/$(p).fma))
%-pdlang.out: %.pd $(PDLANG_BIN) host.o
	@$(render_env) sh $(TESTS)/tools/render.sh pdlang $(patch_pd) $@ $(patch_events)
%-libpd.out: %.pd $(PDLANG_BIN) host.o
	@$(render_env) sh $(TESTS)/tools/render.sh libpd $(patch_pd) $@ $(patch_events)
%-hvcc.out: %.pd $(PDLANG_BIN) host.o
	@$(render_env) RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref) sh $(TESTS)/tools/render.sh hvcc $(patch_pd) $@ \
	    $(patch_events)
%-hvcc-wasm32.out: %.pd $(PDLANG_BIN) host-wasm32.o
	@$(render_env) RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref) TARGET=wasm32 sh $(TESTS)/tools/render.sh hvcc \
	    $(patch_pd) $@ $(patch_events)
%-hvcc-thumbv7em.out: %.pd $(PDLANG_BIN) host-thumbv7em.o
	@$(render_env) RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref) TARGET=thumbv7em sh $(TESTS)/tools/render.sh hvcc \
	    $(patch_pd) $@ $(patch_events)
# A derived `<row>-thumbv7em-m7` row (an ARM_CPU.<patch> := cortex-m7 argument, tools/cases.py derived_rows): the
# thumbv7em build with -mcpu=cortex-m7, linked with host-thumbv7em-m7.o by $(ARM_M7_CC), never run.
%-hvcc-thumbv7em-m7.out: %.pd $(PDLANG_BIN) host-thumbv7em-m7.o
	@$(render_env) RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref) TARGET=thumbv7em ARM_CPU=cortex-m7 \
	    sh $(TESTS)/tools/render.sh hvcc $(patch_pd) $@ $(patch_events)
# A derived `<row>-hb<N>` row (tools/cases.py host_block_rows): the row's build, the host calling in blocks of N frames.
define host_block_rules
%-libpd-hb$(1).out: %.pd $$(PDLANG_BIN) host.o
	@$$(render_env) HOST_BLOCK=$(1) sh $$(TESTS)/tools/render.sh libpd $$(patch_pd) $$@ $$(patch_events)
%-pdlang-hb$(1).out: %.pd $$(PDLANG_BIN) host.o
	@$$(render_env) HOST_BLOCK=$(1) sh $$(TESTS)/tools/render.sh pdlang $$(patch_pd) $$@ $$(patch_events)
%-hvcc-hb$(1).out: %.pd $$(PDLANG_BIN) host.o
	@$$(render_env) RECEIVE_ALL=$$(patch_receive_all)$$(patch_hvcc_ref) HOST_BLOCK=$(1) \
	    sh $$(TESTS)/tools/render.sh hvcc $$(patch_pd) $$@ $$(patch_events)
endef
$(foreach b,$(HOST_BLOCKS),$(eval $(call host_block_rules,$(b))))
# A derived `<row>-fmathhost` row (tools/cases.py fmath_host_rows): the row's build with -fmath=host, linked with the
# libm map (each pdlang_* import its libm function), so it renders the row's own output byte for byte. Its `nolibm`
# check reads the undefined symbols of both builds (<row>.undef, render.sh), so the patch's FMATH_HOST argument (its
# row file, through ARG_PATCHES) is a prerequisite of all its outputs: a row rendered before the argument came is
# rendered again.
HOSTMATH_SRC := $(TESTS)/../examples/host-c/hostmath_libm.c $(TESTS)/../include/pdlang.h
hostmath_libm.o: $(HOSTMATH_SRC)
	$(CC) -O2 -Wall -c $< -o $@
%-libpd-fmathhost.out: %.pd $(PDLANG_BIN) host.o hostmath_libm.o
	@$(render_env) FMATH_HOST=hostmath_libm.o sh $(TESTS)/tools/render.sh libpd $(patch_pd) $@ $(patch_events)
%-pdlang-fmathhost.out: %.pd $(PDLANG_BIN) host.o hostmath_libm.o
	@$(render_env) FMATH_HOST=hostmath_libm.o sh $(TESTS)/tools/render.sh pdlang $(patch_pd) $@ $(patch_events)
%-hvcc-fmathhost.out: %.pd $(PDLANG_BIN) host.o hostmath_libm.o
	@$(render_env) RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref) FMATH_HOST=hostmath_libm.o \
	    sh $(TESTS)/tools/render.sh hvcc $(patch_pd) $@ $(patch_events)
# A derived `<row>-fsingle` row (an INEXACT argument's `fprecision=single`, tools/cases.py inexact_rows): the libpd /
# pdlang row's build with -fprecision=single, judged by `tol` against the row's own render.
%-libpd-fsingle.out: %.pd $(PDLANG_BIN) host.o
	@$(render_env) FPRECISION=single sh $(TESTS)/tools/render.sh libpd $(patch_pd) $@ $(patch_events)
%-pdlang-fsingle.out: %.pd $(PDLANG_BIN) host.o
	@$(render_env) FPRECISION=single sh $(TESTS)/tools/render.sh pdlang $(patch_pd) $@ $(patch_events)
# A derived `<row>-fmathowl` row (an INEXACT argument's `fmath=host`: libpd, pdlang and hvcc rows) and `<row>-fsingleowl`
# row (`fprecision=single+fmath=host`: libpd and pdlang rows): the row's build with -fmath=host (and
# -fprecision=single) linked with the OWL map OWL_HOSTMATH, an absolute path to libowl_hostmath.a
# (tests/tools/inexact/build_owl_hostmath.sh: each pdlang_* import OwlProgram's kernel, with the firmware-size tables, as
# on the pedal), judged by `tol` against the row's own render. OWL_HOSTMATH unset: the render is empty and its .log
# names the variable, so each such row's `tol` fails with that line (as an hvcc golden fails without
# $PDLANG_HVCC_SRC). $(call owl_render,<mode>,<settings>) is the render, <settings> render.sh's further variables.
OWL_HOSTMATH ?=
owl_render = $(if $(OWL_HOSTMATH),$(render_env) $(2) FMATH_HOST=$(OWL_HOSTMATH) sh $(TESTS)/tools/render.sh $(1) \
    $(patch_pd) $@ $(patch_events),{ echo "OWL_HOSTMATH is unset: set it to the OWL map libowl_hostmath.a \
    (tests/tools/inexact/build_owl_hostmath.sh)" > $(@:.out=.log); rm -f $(@:.out=.undef); : > $(@:.out=.trace); : > $@; })
%-libpd-fmathowl.out: %.pd $(PDLANG_BIN) host.o $(OWL_HOSTMATH)
	@$(call owl_render,libpd)
%-pdlang-fmathowl.out: %.pd $(PDLANG_BIN) host.o $(OWL_HOSTMATH)
	@$(call owl_render,pdlang)
%-hvcc-fmathowl.out: %.pd $(PDLANG_BIN) host.o $(OWL_HOSTMATH)
	@$(call owl_render,hvcc,RECEIVE_ALL=$(patch_receive_all)$(patch_hvcc_ref))
%-libpd-fsingleowl.out: %.pd $(PDLANG_BIN) host.o $(OWL_HOSTMATH)
	@$(call owl_render,libpd,FPRECISION=single)
%-pdlang-fsingleowl.out: %.pd $(PDLANG_BIN) host.o $(OWL_HOSTMATH)
	@$(call owl_render,pdlang,FPRECISION=single)
# The C externals library rows (an EXT_LIB.<patch> := 1 argument, tools/cases.py ext_lib_rows): the pdlang row's build
# linked with externals/build.sh's library for its target, extlib/<target>/libpdlang_ext.a (native, wasm32, arm: every
# built-in class, no runtime: the patch object carries it), each built once a run, an order-only prerequisite of the
# rows' outputs, as libpd_render is of the goldens; it is built again when a file of externals/ it is built from
# changes. render.sh links it (EXT_LIB) in place of the classes it builds for a native row: `<row>-extlib` natively for
# -march=x86-64, `<row>-extlib-wasm32` with host-wasm32.o under wasmtime (with a stack of EXT_LIB_WASM32_STACK bytes
# when the patch has that argument), `<row>-extlib-thumbv7em` with the OWL device flags and host-thumbv7em.o, never run.
# An EXT_LIB patch with an ORACLE_C argument (another repository's classes) links, in place of libpdlang_ext.a, the
# library of its ORACLE_C classes alone, extlib-c/<patch>/<target>/libpdlang_c.a (externals/build.sh --classes: the
# sources relative to ROOT_DIR, the patch's ORACLE_INC folders, its ORACLE_SHARED sources as --shared, the build.sh
# flags of the target), as a user of such a library links it (a native or wasm32 link with -Wl,--gc-sections when it
# has shared sources: render.sh); it is an order-only prerequisite of the patch's rows, built again when one of its
# sources or headers changes, or the patch's argument values (its stamp, oracle_c_stamp). A source that needs C flags of its own for a cross target (a library's `cross-cflags`)
# does not build here. No row links a runtime library; extrt/<target>/libpdlang_extrt.a (build.sh --extrt-only), what an
# object built with -fextrt=external links, is built for `make extlib`'s checks of the runtime itself.
# (EXT_DIR, EXT_SRC and the rules of the libraries and runtimes are at the top of this file.)
# ext_lib_c_rule <target>: the rule of extlib-c/<patch>/<target>/libpdlang_c.a, the stem the patch
define ext_lib_c_rule
extlib-c/%/$(1)/libpdlang_c.a: $$(EXT_SRC)
	@mkdir -p $$(dir $$@)
	@printf '%s\n' $$(foreach i,$$(call oracle_c_items,$$*),$$(firstword $$(subst =, ,$$(i))):$$(word 2,$$(subst =, \
	    ,$$(i)))) > $$(dir $$@)classes.in
	@WASI_SDK=$$(WASI_SDK) ARM_GNU_BIN=$$(ARM_GNU_BIN) sh $$(EXT_DIR)/build.sh $(1) $$(dir $$@) --classes \
	    $$(dir $$@)classes.in --src $$(ROOT_DIR) $$(addprefix --inc ,$$(call oracle_c_inc,$$*)) \
	    $$(addprefix --shared ,$$(ORACLE_SHARED.$$*)) --lib pdlang_c \
	    > $$(dir $$@)build.log 2>&1 || { cat $$(dir $$@)build.log >&2; grep '^fail' $$(dir $$@)classes.txt >&2; \
	    echo "$$@: externals/build.sh $(1) --classes failed" >&2; rm -f $$@; exit 1; }
endef
$(foreach t,native wasm32 arm,$(eval $(call ext_lib_c_rule,$(t))))
EXT_LIB_C_PATCHES := $(filter $(patsubst EXT_LIB.%,%,$(filter EXT_LIB.%,$(.VARIABLES))),$(ORACLE_C_PATCHES))
# ext_lib <target>: the libraries the patch's `-extlib*` row for that target links
ext_lib = $(if $(filter $*,$(EXT_LIB_C_PATCHES)),extlib-c/$*/$(1)/libpdlang_c.a,extlib/$(1)/libpdlang_ext.a)
$(foreach p,$(EXT_LIB_C_PATCHES),$(foreach t,native wasm32 arm,$(eval extlib-c/$(p)/$(t)/libpdlang_c.a: \
    $(call oracle_c_files,$(p)) $(call oracle_c_stamp,$(p)))))
$(foreach p,$(EXT_LIB_C_PATCHES),$(eval $(p)-pdlang-extlib.out: | extlib-c/$(p)/native/libpdlang_c.a))
$(foreach p,$(EXT_LIB_C_PATCHES),$(eval $(p)-pdlang-extlib-wasm32.out: | extlib-c/$(p)/wasm32/libpdlang_c.a))
$(foreach p,$(EXT_LIB_C_PATCHES),$(eval $(p)-pdlang-extlib-thumbv7em.out: | extlib-c/$(p)/arm/libpdlang_c.a))
%-pdlang-extlib.out: %.pd $(PDLANG_BIN) host.o | extlib/native/libpdlang_ext.a
	@$(render_env) EXT_LIB='$(call ext_lib,native)' sh $(TESTS)/tools/render.sh pdlang $(patch_pd) $@ \
	    $(patch_events)
%-pdlang-extlib-wasm32.out: %.pd $(PDLANG_BIN) host-wasm32.o | extlib/wasm32/libpdlang_ext.a
	@$(render_env) EXT_LIB='$(call ext_lib,wasm32)' WASM_STACK=$(EXT_LIB_WASM32_STACK.$*) TARGET=wasm32 \
	    sh $(TESTS)/tools/render.sh pdlang $(patch_pd) $@ $(patch_events)
%-pdlang-extlib-thumbv7em.out: %.pd $(PDLANG_BIN) host-thumbv7em.o | extlib/arm/libpdlang_ext.a
	@$(render_env) EXT_LIB='$(call ext_lib,arm)' TARGET=thumbv7em sh $(TESTS)/tools/render.sh pdlang \
	    $(patch_pd) $@ $(patch_events)

# Goldens: vanilla Pd through libpd, at SR and FRAMES or the rate and length its folder's qualifiers give.
libpd_render: $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@

# The oracle binary is rebuilt with the build directory, so it is order-only: a golden depends on what decides its
# content (the patch, libpd and the oracle's source), and survives make clean. Each golden is rendered twice when it
# is made and kept only if both renders are byte for byte equal (audio and trace); otherwise neither file is left.
# $(call libpd_golden_rules,<folder>,<sr>,<frames>): the rules of golden/<folder>/, for the plain folder and each
# qualified one (LIBPD_DIRS), as the hvcc goldens'. Its .verify is a manual re-check of an existing golden (e.g. after a CI
# image change): a second render, compared byte for byte (audio and trace), never a file, so always run.
LIBPD_DIRS := $(sort libpd $(foreach v,$(filter LIBPD_GOLDEN.%,$(.VARIABLES)),$(patsubst golden/%/,%,$(dir $($(v))))))
define libpd_golden_rules
golden/$(1)/%.out: %.pd $$(LIBPD)/lib/libpd.a $$(TESTS)/oracle/libpd_render.c $$(TESTS)/input.h $$(TESTS)/events.h | libpd_render
	@mkdir -p $$(dir $$@)$$(call gc_get,-)
	@$$(gc_skip)./libpd_render $$(libpd_sends) $$(patch_pd) $$@ $$(@:.out=.trace) $(2) $(3) $$(patch_events)
	@$$(gc_skip)./libpd_render $$(libpd_sends) $$(patch_pd) $$(@:.out=.out2) $$(@:.out=.trace2) $(2) $(3) \
	    $$(patch_events)
	@$$(gc_skip)if ! cmp -s $$@ $$(@:.out=.out2); then echo "golden: $$@: audio differs on a second render"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2); exit 1; fi
	@$$(gc_skip)if ! cmp -s $$(@:.out=.trace) $$(@:.out=.trace2); then echo "golden: $$(@:.out=.trace): trace differs on a second render"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2); exit 1; fi
	@$$(gc_skip)rm -f $$(@:.out=.out2) $$(@:.out=.trace2)$$(gc_put)

golden/$(1)/%.verify: golden/$(1)/%.out %.pd | libpd_render
	@./libpd_render $$(if $$(filter $$*,$$(TAPPED)),tap/$$*.pd,$$(if $$(filter $$*,$$(SOUNDED)),sf/$$*.pd,$$(word 2,$$^))) $$(@:.verify=.out2) $$(@:.verify=.trace2) $(2) $(3) $$(patch_events)
	@cmp -s $$< $$(@:.verify=.out2) || { echo "golden-check: $$<: audio differs on a second render"; exit 1; }
	@cmp -s $$(<:.out=.trace) $$(@:.verify=.trace2) || { echo "golden-check: $$(<:.out=.trace): trace differs on a second render"; exit 1; }
endef
$(foreach d,$(LIBPD_DIRS),$(eval $(call libpd_golden_rules,$(d),$(call golden_sr,$(d)),$(call golden_frames,$(d)))))

# The goldens of a derived `<row>-hb<N>` row whose patch has host events or an adc~ (tools/cases.py host_block_rows):
# Pd's buffered render at host block N (libpd_render --host-block N), computed ahead (golden/libpd-hb<N>/) or, for an
# adc~, with its input 64 frames late (golden/libpd-hb<N>-in/, --in). Rendered twice and kept only when both agree,
# as a libpd golden; golden-check renders each again.
define host_block_goldens
golden/libpd-hb$(1)$(2)/%.out: %.pd $$(LIBPD)/lib/libpd.a $$(TESTS)/oracle/libpd_render.c $$(TESTS)/input.h \
    $$(TESTS)/events.h | libpd_render
	@mkdir -p $$(dir $$@)$$(call gc_get,-)
	@$$(gc_skip)./libpd_render --host-block $(1) $(3) $$(patch_pd) $$@ $$(@:.out=.trace) $$(SR) $$(FRAMES) $$(patch_events)
	@$$(gc_skip)./libpd_render --host-block $(1) $(3) $$(patch_pd) $$(@:.out=.out2) $$(@:.out=.trace2) $$(SR) \
	    $$(FRAMES) $$(patch_events)
	@$$(gc_skip)if ! cmp -s $$@ $$(@:.out=.out2) || ! cmp -s $$(@:.out=.trace) $$(@:.out=.trace2); then \
	  echo "golden: $$@: a second render differs"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2); exit 1; fi
	@$$(gc_skip)rm -f $$(@:.out=.out2) $$(@:.out=.trace2)$$(gc_put)
golden/libpd-hb$(1)$(2)/%.verify: golden/libpd-hb$(1)$(2)/%.out %.pd | libpd_render
	@./libpd_render --host-block $(1) $(3) $$(word 2,$$^) $$(@:.verify=.out2) $$(@:.verify=.trace2) $$(SR) \
	    $$(FRAMES) $$(patch_events)
	@cmp -s $$< $$(@:.verify=.out2) && cmp -s $$(<:.out=.trace) $$(@:.verify=.trace2) || \
	    { echo "golden-check: $$<: a second render differs"; exit 1; }
endef
$(foreach b,$(HOST_BLOCKS),$(eval $(call host_block_goldens,$(b),,))$(eval $(call host_block_goldens,$(b),-in,--in)))
$(foreach e,$(EVENTS),$(eval $(foreach b,$(HOST_BLOCKS),golden/libpd-hb$(b)/$(basename $(notdir $(e))).out \
    golden/libpd-hb$(b)-in/$(basename $(notdir $(e))).out): $(e)))

# The golden/libpd/ goldens of the HOST_SEND patches (above; a HOST_GUI one's rows are judged against its GUI golden):
# the host-send oracle, oracle/libpd_hostsend.c, which includes libpd_render.c unchanged and also binds the --sends
# names while the patch loads, so a message the patch sends to one at load is a trace line. A static pattern rule, so
# it takes these goldens from golden/libpd/%.out; only they list its file, so the other libpd goldens' keys do not
# move with it. Rendered twice and kept only when both agree, as a libpd golden; golden-check renders each again.
HOST_SEND_ORACLE := $(TESTS)/oracle/libpd_hostsend.c $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h
HOST_SEND_GOLDENS := $(patsubst %,golden/libpd/%.out,$(filter-out $(HOST_GUI_PATCHES),$(HOST_SEND_PATCHES)))
libpd_render_hostsend: $(HOST_SEND_ORACLE) $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@
$(HOST_SEND_GOLDENS): golden/libpd/%.out: %.pd $(LIBPD)/lib/libpd.a $(HOST_SEND_ORACLE) | libpd_render_hostsend
	@mkdir -p $(dir $@)$(call gc_get,-)
	@$(gc_skip)./libpd_render_hostsend $(libpd_sends) $(patch_pd) $@ $(@:.out=.trace) $(SR) $(FRAMES) $(patch_events)
	@$(gc_skip)./libpd_render_hostsend $(libpd_sends) $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(SR) $(FRAMES) \
	    $(patch_events)
	@$(gc_skip)if ! cmp -s $@ $(@:.out=.out2) || ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then \
	  echo "golden: $@: a second render differs"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@$(gc_skip)rm -f $(@:.out=.out2) $(@:.out=.trace2)$(gc_put)
$(HOST_SEND_GOLDENS:.out=.verify): golden/libpd/%.verify: golden/libpd/%.out %.pd | libpd_render_hostsend
	@./libpd_render_hostsend $(libpd_sends) $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) $(FRAMES) \
	    $(patch_events)
	@cmp -s $< $(@:.verify=.out2) && cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || \
	    { echo "golden-check: $<: a second render differs"; exit 1; }

# The goldens of a HOST_GUI patch's rows (above): the GUI oracle, oracle/libpd_gui.c, which includes libpd_render.c
# unchanged and adds the user actions of the patch's .gui file and the display lines (docs/DESIGN-host-gui.md section
# 5), its own binary and golden folder, golden/libpd-gui/. Only these goldens list its files (gui_events.h,
# libpd_gui.c, g_all_guis.h), so the libpd goldens' keys do not move with them. Rendered twice and kept only when both
# agree, as a libpd golden; golden-check renders each again. A `#off` row names no golden: `make
# golden/libpd-gui/<patch>.out` (tests/Makefile) renders one directly.
GUI_ORACLE := $(TESTS)/oracle/libpd_gui.c $(TESTS)/oracle/libpd_render.c $(TESTS)/oracle/g_all_guis.h \
    $(TESTS)/gui_events.h $(TESTS)/input.h $(TESTS)/events.h
libpd_render_gui: $(GUI_ORACLE) $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@
golden/libpd-gui/%.out: %.pd $(LIBPD)/lib/libpd.a $(GUI_ORACLE) | libpd_render_gui
	@mkdir -p $(dir $@)$(call gc_get,-)
	@$(gc_skip)./libpd_render_gui $(libpd_gui_file) $(libpd_sends) $(patch_pd) $@ $(@:.out=.trace) $(SR) $(FRAMES) \
	    $(patch_events)
	@$(gc_skip)./libpd_render_gui $(libpd_gui_file) $(libpd_sends) $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(SR) \
	    $(FRAMES) $(patch_events)
	@$(gc_skip)if ! cmp -s $@ $(@:.out=.out2) || ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then \
	  echo "golden: $@: a second render differs"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@$(gc_skip)rm -f $(@:.out=.out2) $(@:.out=.trace2)$(gc_put)
golden/libpd-gui/%.verify: golden/libpd-gui/%.out %.pd | libpd_render_gui
	@./libpd_render_gui $(libpd_gui_file) $(libpd_sends) $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) \
	    $(FRAMES) $(patch_events)
	@cmp -s $< $(@:.verify=.out2) && cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || \
	    { echo "golden-check: $<: a second render differs"; exit 1; }

# The goldens of a HOST_MIDI patch's rows (above): the MIDI oracle, oracle/libpd_midi.c, which includes libpd_render.c
# unchanged and sets libpd's MIDI output hooks, each message a trace line in host.c's --sends form, its own binary and
# golden folder, golden/libpd-midi/. Only these goldens list its file, so the libpd goldens' keys do not move with
# it. Rendered twice and kept only when both agree, as a libpd golden; golden-check renders each again.
MIDI_ORACLE := $(TESTS)/oracle/libpd_midi.c $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h
libpd_render_midi: $(MIDI_ORACLE) $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@
golden/libpd-midi/%.out: %.pd $(LIBPD)/lib/libpd.a $(MIDI_ORACLE) | libpd_render_midi
	@mkdir -p $(dir $@)$(call gc_get,-)
	@$(gc_skip)./libpd_render_midi $(libpd_sends) $(patch_pd) $@ $(@:.out=.trace) $(SR) $(FRAMES) $(patch_events)
	@$(gc_skip)./libpd_render_midi $(libpd_sends) $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(SR) $(FRAMES) \
	    $(patch_events)
	@$(gc_skip)if ! cmp -s $@ $(@:.out=.out2) || ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then \
	  echo "golden: $@: a second render differs"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@$(gc_skip)rm -f $(@:.out=.out2) $(@:.out=.trace2)$(gc_put)
golden/libpd-midi/%.verify: golden/libpd-midi/%.out %.pd | libpd_render_midi
	@./libpd_render_midi $(libpd_sends) $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) $(FRAMES) \
	    $(patch_events)
	@cmp -s $< $(@:.verify=.out2) && cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || \
	    { echo "golden-check: $<: a second render differs"; exit 1; }

# The goldens of an ORACLE_C patch's rows (above): the linked-C oracle, oracle/libpd_c.c, which includes libpd_render.c
# unchanged and calls each setup of ORACLE_C_SETUPS (`X(<setup>) ...`, -D) right after libpd_init(), before the patch
# opens, with libpd's print hook still the start-up one (a setup's console posts are no part of the patch's trace). A
# binary per patch, oracle-c/<patch>/libpd_render_c, with the patch's sources and its ORACLE_SHARED and ORACLE_ONLY
# sources (each once, linked beside the classes) built by $(CC) -O2 -DPD (Pd's own build of an external defines PD) against libpd's
# headers and the ORACLE_INC folders, and its golden folder, golden/libpd-c/. The binary and the golden are made
# again when one of those files is newer, or when the patch's argument values change (its stamp,
# golden/libpd-c/<patch>.args, oracle_c_stamp above: a value that adds an older file or drops one), not otherwise.
# The golden's key holds the oracle's files, the sources, the shared and oracle-only sources and the include folders'
# headers, never the stamp; only these goldens list them, so the libpd goldens' keys do not move with them. Rendered
# twice and kept only when both agree, as a libpd golden; golden-check renders each again.
C_ORACLE := $(TESTS)/oracle/libpd_c.c $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h
oracle_c_cc = $(CC) -O2 -w -DPD -I$(LIBPD)/include/libpd $(addprefix -I,$(call oracle_c_inc,$*))
# the object of the shared source $(s) (relative to ROOT_DIR), named by its path: shared_src_shared_random.o
oracle_shared_o = shared_$(subst /,_,$(basename $(s))).o
oracle-c/%/libpd_render_c: $(C_ORACLE) $(LIBPD)/lib/libpd.a
	@mkdir -p $(dir $@)
	@$(foreach i,$(call oracle_c_items,$*),$(oracle_c_cc) -c $(ROOT_DIR)/$(word 2,$(subst =, ,$(i))) \
	    -o $(dir $@)$(firstword $(subst =, ,$(i))).o &&) \
	  $(foreach s,$(ORACLE_SHARED.$*) $(ORACLE_ONLY.$*),$(oracle_c_cc) -c $(ROOT_DIR)/$(s) -o $(dir $@)$(oracle_shared_o) &&) \
	  $(CC) -O2 -Wall -I$(LIBPD)/include/libpd '-DORACLE_C_SETUPS=$(foreach s,$(call oracle_c_setups,$*),X($(s)))' \
	    $< $(foreach s,$(call oracle_c_setups,$*),$(dir $@)$(s).o) \
	    $(foreach s,$(ORACLE_SHARED.$*) $(ORACLE_ONLY.$*),$(dir $@)$(oracle_shared_o)) $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@
$(foreach p,$(ORACLE_C_PATCHES),$(eval golden/libpd-c/$(p).out oracle-c/$(p)/libpd_render_c: $(call oracle_c_files,$(p)) \
    $(call oracle_c_stamp,$(p))))
golden/libpd-c/%.out: %.pd $(LIBPD)/lib/libpd.a $(C_ORACLE) | oracle-c/%/libpd_render_c
	@mkdir -p $(dir $@)$(call gc_get,-)
	@$(gc_skip)./oracle-c/$*/libpd_render_c $(libpd_sends) $(patch_pd) $@ $(@:.out=.trace) $(SR) $(FRAMES) $(patch_events)
	@$(gc_skip)./oracle-c/$*/libpd_render_c $(libpd_sends) $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(SR) \
	    $(FRAMES) $(patch_events)
	@$(gc_skip)if ! cmp -s $@ $(@:.out=.out2) || ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then \
	  echo "golden: $@: a second render differs"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@$(gc_skip)rm -f $(@:.out=.out2) $(@:.out=.trace2)$(gc_put)
golden/libpd-c/%.verify: golden/libpd-c/%.out %.pd | oracle-c/%/libpd_render_c
	@./oracle-c/$*/libpd_render_c $(libpd_sends) $(word 2,$^) $(@:.verify=.out2) $(@:.verify=.trace2) $(SR) \
	    $(FRAMES) $(patch_events)
	@cmp -s $< $(@:.verify=.out2) && cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || \
	    { echo "golden-check: $<: a second render differs"; exit 1; }

# hvcc goldens: mainline hvcc's own C. tests/oracle/hvcc_render.sh runs hvcc on the patch (tests/oracle/hvcc_gen.py,
# with the hvcc venv's Python, $PDLANG_HVCC_PY), builds its C with the host tests/oracle/hvcc_render.c in
# hvcc/<patch>/<n>/ and renders: the format, FRAMES, rate, input and host events of libpd_render. A golden depends
# on the patch, the oracle's files and hvcc's own (the checkout at $PDLANG_HVCC_SRC). Each render is a separate hvcc
# build (hvcc gives every object a fresh random id per build): the golden is rendered twice and kept only if both
# renders are byte for byte equal, as a libpd golden. The hvcc reference store (tests/tools/refcache.py) is not used.
# The rules are one template per base, hvcc_golden_rules and wasm_golden_rules (below), made for each golden folder
# the rows name (HVCC_DIRS, WASM_DIRS) and the plain one: the folder's qualifiers give the render's rate, length,
# host sends and descriptor (golden_sr ... golden_info).
HVCC_ORACLE := $(TESTS)/oracle/hvcc_render.c $(TESTS)/oracle/hvcc_render.sh $(TESTS)/oracle/hvcc_gen.py \
    $(TESTS)/oracle/hvcc_meta.py $(TESTS)/input.h $(TESTS)/events.h
HVCC_FILES := $(if $(HVCC_REF),$(if $(PDLANG_HVCC_SRC),$(shell find $(PDLANG_HVCC_SRC)/hvcc -type f \
    -not -path '*/__pycache__/*' 2> /dev/null)))

# The golden cache (tests/README.md "Golden cache"), with GOLDEN_CACHE set to its folder: each golden rule's recipe
# looks its golden up there first (tools/goldcache.sh get: the key is the golden's folder name and the content of its
# prerequisites, $^, libpd.a standing for the CI image tag and hvcc's files for GC_HVCC, the hash of them all,
# computed once per run, and an ORACLE_C patch's stamp left out) and on a hit links the entry's files and skips its render lines (gc_skip); after a render it
# stores the golden (gc_put). `check` and `golden` begin goldcache.log with the run's start time and print `golden: <n>
# rendered, <m> from cache`, with how many hits were rendered before the run began and the newest hit's render time,
# and `golden-prune` removes the entries no golden of the tree links to whose last use is older than DAYS days. An
# fma facts file (golden/hvcc/<patch>.fma, FMA_FACTS) is kept, counted and pruned as a golden is.
# `golden-key ROW=<row>` prints the key and manifest of each golden of the rows ROW matches (a pattern as in ROWS),
# rendering nothing: each of those goldens is made out of date (the prerequisite gc-key-force, left out of the key),
# and its recipe runs gc_get as `goldcache.sh key` with every other line skipped. Unset: gc_get, gc_skip, gc_put and
# gc_report are empty, so the recipes are the same.
ifneq ($(GOLDEN_CACHE),)
GC_SH := sh $(TESTS)/tools/goldcache.sh
GC_HVCC := $(or $(if $(HVCC_FILES),$(shell cd $(PDLANG_HVCC_SRC) && find hvcc -type f -not -path '*/__pycache__/*' \
    | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-64)),-)
# The folders a key names a prerequisite relative to (goldcache.sh get), the first holding it: tests/ itself (no
# label), then the location variables' (a run's patches, row files and the arguments' root, when they are not in
# tests/): a file is named alike in every checkout and session, and a patch of another repository's
# PATCHES_DIR as `patches/<family>/<patch>.pd`, as the suite's own. A SOURCE patch and its abstractions are relative
# paths already, `src/<patch>/<file>`, so they need no root.
GC_ROOTS := .=$(TESTS):patches=$(PATCHES_DIR):cases=$(CASES_DIR):root=$(ROOT_DIR)
gc_files = $(filter-out $(HVCC_FILES) $(LIBPD)/lib/libpd.a gc-key-force $(call oracle_c_stamp,%) golden/source/%,$^)
ifneq ($(filter golden-key,$(MAKECMDGOALS)),)
ifneq ($(filter-out golden-key,$(MAKECMDGOALS)),)
$(error golden-key: run it alone, without other goals)
endif
GC_KEY_GOLDENS := $(if $(ROW),$(shell python3 $(TESTS)/tools/cases.py --goldens --match '$(ROW)' $(CASES)))
ifeq ($(GC_KEY_GOLDENS),)
$(error golden-key: ROW='$(ROW)' names no golden of cases/*.mk)
endif
.PHONY: golden-key gc-key-force
golden-key: $(GC_KEY_GOLDENS)
$(GC_KEY_GOLDENS): gc-key-force
gc-key-force: ;
gc_get = && $(GC_SH) key $(GOLDEN_CACHE) $(GC_ROOTS) $(1) $@ $(gc_files)
gc_skip = true ||
gc_put =
else
gc_get = && $(GC_SH) get $(GOLDEN_CACHE) $(GC_ROOTS) $(1) $@ $(gc_files)
gc_skip = [ -e $(patsubst %.out,%,$@).gchit ] ||
gc_put = && $(GC_SH) put $(GOLDEN_CACHE) $@ $(CURDIR)/goldcache.log
endif
gc_report = @$(GC_SH) report $(CURDIR)/goldcache.log
$(shell mkdir -p $(GOLDEN_CACHE))
ifneq ($(filter check golden golden-prune,$(MAKECMDGOALS)),)
$(shell $(GC_SH) start $(CURDIR)/goldcache.log)
endif
golden: ; $(gc_report)
DAYS ?= 14
golden-prune: $(GOLDENS) $(FMA_FACTS)
	@$(GC_SH) prune $(GOLDEN_CACHE) $(DAYS) $(GOLDENS) $(FMA_FACTS)
else ifneq ($(filter golden-prune,$(MAKECMDGOALS)),)
$(error golden-prune: set GOLDEN_CACHE=<the golden cache folder>)
else ifneq ($(filter golden-key,$(MAKECMDGOALS)),)
$(error golden-key: set GOLDEN_CACHE=<the golden cache folder>)
endif
# $(call hvcc_render,<sends>): the hvcc oracle, tracing each host send when <sends> is 1.
hvcc_render = HOST_SENDS=$(1) sh $(TESTS)/oracle/hvcc_render.sh
# $(call hvcc_info,<path>,<info>): the PARAM_INFO setting of an hvcc render whose descriptor goes to <path> when
# <info> is 1 (a golden with the -info qualifier); empty otherwise, so no descriptor is written.
hvcc_info = PARAM_INFO=$(if $(2),$(1))
HVCC_DIRS := $(sort hvcc $(patsubst golden/%/,%,$(dir $(call hvcc_goldens,$(GOLDENS)))))
WASM_DIRS := $(sort hvcc-wasm32 $(patsubst golden/%/,%,$(dir $(filter golden/hvcc-wasm32%,$(GOLDENS)))))
# $(call hvcc_golden_rules,<folder>,<sr>,<frames>,<sends>,<info>): the rules of golden/<folder>/.
define hvcc_golden_rules
golden/$(1)/%.out: %.pd $$(HVCC_ORACLE) $$(HVCC_FILES)
	@mkdir -p $$(dir $$@)$$(call gc_get,$$(GC_HVCC))
	@$$(gc_skip)$$(call hvcc_info,$$(@:.out=.info),$(5)) $$(call hvcc_render,$(4)) $$(patch_pd) $$@ $$(@:.out=.trace) $(2) $(3) \
	    hvcc/$$*/1 $$(patch_events)
	@$$(gc_skip)$$(call hvcc_info,$$(@:.out=.info2),$(5)) $$(call hvcc_render,$(4)) $$(patch_pd) $$(@:.out=.out2) $$(@:.out=.trace2) $(2) \
	    $(3) hvcc/$$*/2 $$(patch_events)
	@$$(gc_skip)if ! cmp -s $$@ $$(@:.out=.out2); then echo "golden: $$@: audio differs on a second render"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info) $$(@:.out=.info2); exit 1; fi
	@$$(gc_skip)if ! cmp -s $$(@:.out=.trace) $$(@:.out=.trace2); then echo "golden: $$(@:.out=.trace): trace differs on a second render"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info) $$(@:.out=.info2); exit 1; fi
	@$$(gc_skip)if [ -n "$(5)" ] && ! cmp -s $$(@:.out=.info) $$(@:.out=.info2); then \
	  echo "golden: $$(@:.out=.info): descriptor differs on a second render"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info) $$(@:.out=.info2); exit 1; fi
	@$$(gc_skip)rm -f $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info2)$$(gc_put)

golden/$(1)/%.verify: golden/$(1)/%.out %.pd
	@$$(call hvcc_info,$$(@:.verify=.info2),$(5)) $$(call hvcc_render,$(4)) $$(if $$(filter $$*,$$(TAPPED)),tap/$$*.pd,$$(if $$(filter $$*,$$(SOUNDED)),sf/$$*.pd,$$(word 2,$$^))) $$(@:.verify=.out2) $$(@:.verify=.trace2) $(2) $(3) hvcc/$$*/v $$(patch_events)
	@cmp -s $$< $$(@:.verify=.out2) || { echo "golden-check: $$<: audio differs on a second render"; exit 1; }
	@cmp -s $$(<:.out=.trace) $$(@:.verify=.trace2) || { echo "golden-check: $$(<:.out=.trace): trace differs on a second render"; exit 1; }
	@[ -z "$(5)" ] || cmp -s $$(<:.out=.info) $$(@:.verify=.info2) || \
	    { echo "golden-check: $$(<:.out=.info): descriptor differs on a second render"; exit 1; }
endef
$(foreach d,$(HVCC_DIRS),$(eval $(call hvcc_golden_rules,$(d),$(call golden_sr,$(d)),$(call golden_frames,$(d)),$(call \
    golden_sends,$(d)),$(call golden_info,$(d)))))
# hvcc's fma facts of a patch (patch_ir_facts, above): in the golden cache as a golden is, keyed on the same inputs
# as its hvcc golden's C (the patch, the copy's and abstractions' prerequisites fma_of adds, hvcc's files as GC_HVCC,
# the image) and on hvcc_gen.py and _fma.py, so a hit runs no hvcc.
golden/hvcc/%.fma: %.pd $(TESTS)/oracle/hvcc_gen.py $(CHECKS_DIR)/_fma.py $(HVCC_FILES)
	@mkdir -p $(dir $@)$(call gc_get,$(GC_HVCC))
	@$(gc_skip)rm -rf hvccfma/$*
	@$(gc_skip)mkdir -p hvccfma/$*
	@$(gc_skip)"$${PDLANG_HVCC_PY:?set PDLANG_HVCC_PY (the hvcc venv's python; the CI image sets it)}" \
	    $(TESTS)/oracle/hvcc_gen.py $(patch_pd) hvccfma/$* > hvccfma/$*.log 2>&1 || \
	    { cat hvccfma/$*.log >&2; echo "$@: hvcc failed" >&2; exit 1; }
	@$(gc_skip)python3 $(CHECKS_DIR)/_fma.py --hvcc hvccfma/$*/c > $@.tmp
	@$(gc_skip)mv $@.tmp $@$(gc_put)

# The wasm oracle for the hvcc goldens: hvcc's C built with emscripten and run under wasmtime
# (hvcc_render.sh with HVCC_TARGET=wasm32) into hvcc-wasm32/<patch>.out (+ .trace), compared with the native golden
# the patch's wasm32 rows are judged against (below): the audio as the `exact` check compares it and the trace as the
# `trace` check does (a NaN sample equals any NaN sample, a NaN atom any NaN atom: hvcc's emcc build gives some
# NaNs the other sign). Manual, as golden-check: `make golden-wasm-check`.
#
# A WASM_GOLDEN patch (its argument `WASM_GOLDEN.<patch> := 1`) is one whose emcc build hvcc renders otherwise than
# its native build (a libm result: wasm's libm and glibc's part on its input). Its wasm32 row is then judged against
# golden/hvcc-wasm32<qualifiers>/<patch>.out (+ .trace, .info), hvcc's emcc build's own render (tools/cases.py
# derived_rows), with the qualifiers of its native golden, made as the other goldens are, rendered twice and kept only
# when both renders are identical; it depends on the native golden, so it is made again whenever that is. Its
# golden-wasm-check compares a third emcc render with it.
#
# With ROWS, golden-wasm-check verifies only the hvcc goldens of the rows ROWS selects (SEL_GOLDENS: the native hvcc
# ones), and a ROWS that selects none is an error; without ROWS, every hvcc golden (HVCC_REF).
patch_wasm_golden = $(WASM_GOLDEN.$*)
WASM_CHECK := $(patsubst %.out,%,$(notdir $(call hvcc_goldens,$(SEL_GOLDENS))))
ifneq ($(ROWS),)
ifneq ($(filter golden-wasm-check,$(MAKECMDGOALS)),)
ifeq ($(WASM_CHECK),)
$(error ROWS='$(ROWS)' selects no row judged against an hvcc golden (golden/hvcc<qualifiers>/))
endif
endif
endif
golden-wasm-check: $(WASM_CHECK:%=hvcc-wasm32/%.verify)
	@echo "golden-wasm-check: $(words $(WASM_CHECK)) hvcc goldens, each reproduced by hvcc's emcc build under wasmtime" \
	    "($(words $(foreach p,$(WASM_CHECK),$(if $(WASM_GOLDEN.$(p)),$(p)))) of them by its own emcc golden)"
# A verify's first prerequisite is the patch, its golden (the native one, or the emcc golden of a WASM_GOLDEN patch)
# one of its own.
$(foreach p,$(WASM_CHECK),$(eval hvcc-wasm32/$(p).verify: $(if $(WASM_GOLDEN.$(p)),$(call wasm_golden_of,$(p)), \
    $(call hvcc_golden_of,$(p)))))
hvcc-wasm32/%.verify: %.pd
	@mkdir -p hvcc-wasm32
	@HVCC_TARGET=wasm32 $(call hvcc_info,$(@:.verify=.info),$(patch_param_info)) $(call hvcc_render,$(patch_host_sends)) $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$<)) $(@:.verify=.out) $(@:.verify=.trace) $(patch_sr) $(patch_frames) hvcc/$*/w $(patch_events)
	@g=$(if $(patch_wasm_golden),$(call wasm_golden_of,$*),$(call hvcc_golden_of,$*)); \
	  RESULTS=- $(CHECKS_DIR)/exact $* $(@:.verify=.out) $$g | grep -q ': PASS ' || { echo "golden-wasm-check: $$g: audio differs from hvcc's emcc build"; exit 1; }; \
	  RESULTS=- $(CHECKS_DIR)/trace $* $(@:.verify=.out) $$g | grep -q ': PASS ' || { echo "golden-wasm-check: $${g%.out}.trace: trace differs from hvcc's emcc build"; exit 1; }; \
	  [ -z "$(patch_param_info)" ] || cmp -s $${g%.out}.info $(@:.verify=.info) || \
	    { echo "golden-wasm-check: $${g%.out}.info: descriptor differs from hvcc's emcc build"; exit 1; }

# The patch file these renders read: the tapped or sound-file copy, else the patch (the rules' second prerequisite).
golden_pd = $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$(word 2,$^)))
# $(call wasm_golden_rules,<folder>,<sr>,<frames>,<sends>,<info>): the rules of golden/<folder>/, an hvcc-wasm32
# folder, its native golden in the hvcc folder of the same qualifiers.
define wasm_golden_rules
golden/$(1)/%.out: golden/$(patsubst hvcc-wasm32%,hvcc%,$(1))/%.out %.pd $$(HVCC_ORACLE) \
    $$(TESTS)/oracle/hvcc_wasm_stdio.h $$(HVCC_FILES)
	@mkdir -p $$(dir $$@)$$(call gc_get,$$(GC_HVCC))
	@$$(gc_skip)HVCC_TARGET=wasm32 $$(call hvcc_info,$$(@:.out=.info),$(5)) $$(call hvcc_render,$(4)) $$(golden_pd) $$@ $$(@:.out=.trace) $(2) \
	    $(3) hvcc/$$*/w1 $$(patch_events)
	@$$(gc_skip)HVCC_TARGET=wasm32 $$(call hvcc_info,$$(@:.out=.info2),$(5)) $$(call hvcc_render,$(4)) $$(golden_pd) $$(@:.out=.out2) $$(@:.out=.trace2) \
	    $(2) $(3) hvcc/$$*/w2 $$(patch_events)
	@$$(gc_skip)if ! cmp -s $$@ $$(@:.out=.out2) || ! cmp -s $$(@:.out=.trace) $$(@:.out=.trace2) || \
	  { [ -n "$(5)" ] && ! cmp -s $$(@:.out=.info) $$(@:.out=.info2); }; then \
	  echo "golden: $$@: a second emcc render differs"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info) $$(@:.out=.info2); exit 1; fi
	@$$(gc_skip)rm -f $$(@:.out=.out2) $$(@:.out=.trace2) $$(@:.out=.info2)$$(gc_put)

golden/$(1)/%.verify: golden/$(1)/%.out %.pd
	@HVCC_TARGET=wasm32 $$(call hvcc_info,$$(@:.verify=.info2),$(5)) $$(call hvcc_render,$(4)) $$(golden_pd) $$(@:.verify=.out2) \
	    $$(@:.verify=.trace2) $(2) $(3) hvcc/$$*/wv $$(patch_events)
	@cmp -s $$< $$(@:.verify=.out2) && cmp -s $$(<:.out=.trace) $$(@:.verify=.trace2) || \
	    { echo "golden-check: $$<: a second emcc render differs"; exit 1; }
	@[ -z "$(5)" ] || cmp -s $$(<:.out=.info) $$(@:.verify=.info2) || \
	    { echo "golden-check: $$(<:.out=.info): descriptor differs on a second emcc render"; exit 1; }
endef
$(foreach d,$(WASM_DIRS),$(eval $(call wasm_golden_rules,$(d),$(call golden_sr,$(d)),$(call golden_frames,$(d)),$(call \
    golden_sends,$(d)),$(call golden_info,$(d)))))

# Abstractions: a row's output and its goldens depend on its patch and on every abstraction file the patch loads,
# directly or through another abstraction (tools/absdeps.py: each `#X obj` class found as `<class>.pd` in the folder
# of the file holding the box, the root patch's `declare -path` folders, then the root patch's folder; a link to
# patches/shared/ by its path in the family folder). absdeps.mk holds `absdeps.<patch> := <file>...` for each row's
# patch that loads one, and ABS_PATCHES; a patch that loads none gets no prerequisite. The file is written again when
# a row file, absdeps.py or any .pd of patches/ changes, so a row built while an abstraction was missing (pdlang
# refuses the patch) is built again once the file comes: the new file is newer than the row's output. make validate
# fails on such a missing abstraction (absdeps.problems). Its rule is at the top, with derived.mk's.
include absdeps.mk
ABS_GOLDENS := libpd-gui libpd-midi libpd-c $(foreach b,$(HOST_BLOCKS),libpd-hb$(b) libpd-hb$(b)-in)
$(foreach p,$(ABS_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out) \
    $(foreach g,$(ABS_GOLDENS),golden/$(g)/$(p).out) $(call libpd_golden_of,$(p)) $(call hvcc_golden_of,$(p)) $(call wasm_golden_of,$(p)) \
    $(call fma_of,$(p)): $(absdeps.$(p))))
endif
endif
