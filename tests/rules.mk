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
export PDLANG_BIN CC SR FRAMES LIBPD
# The other targets' toolchains (the CI image's; its environment sets WASI_SDK, WASMTIME and ARM_GNU_BIN): wasm32
# linked by wasi-sdk's clang and run by wasmtime, thumbv7em linked by arm-none-eabi-gcc for the Cortex-M4 with its
# FPU (harness/control_vectors.py's ARM_FLAGS), each with its own nm for tools/render.sh's import scan.
WASI_SDK ?= /opt/wasi-sdk
WASMTIME ?= /opt/wasmtime/wasmtime
ARM_GNU_BIN ?= /opt/arm-gnu/bin
WASM_CC := $(WASI_SDK)/bin/clang --target=wasm32-wasip1 --sysroot=$(WASI_SDK)/share/wasi-sysroot
WASM_NM := $(WASI_SDK)/bin/llvm-nm
ARM_CC := $(ARM_GNU_BIN)/arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs
ARM_NM := $(ARM_GNU_BIN)/arm-none-eabi-nm
export WASMTIME WASM_CC WASM_NM ARM_CC ARM_NM
export PATH := $(TESTS)/checks:$(PATH)

# The patches are in one folder per row family, patches/<family>/ beside cases/<family>.mk (tools/relocate.py keeps
# them there, make validate checks it), plus patches/shared/ for an abstraction several families load (each of their
# folders holds a link to it). A patch's name is unique across the folders, so a row <patch>-<mode> finds its patch
# through VPATH.
VPATH := $(patsubst %/,%,$(sort $(dir $(wildcard $(TESTS)/patches/*/*.pd))))

CASES := $(sort $(wildcard $(TESTS)/cases/*.mk))
# The rows of cases/*.mk and those the suite derives from its hvcc-golden rows (tools/cases.py derived_rows): each
# `<patch>-hvcc` row judged against golden/hvcc/<patch>.out also runs as `<patch>-hvcc-wasm32` (pdlang's wasm32
# build, run under wasmtime, with the row's checks against the same golden) and `<patch>-hvcc-thumbv7em` (pdlang's
# thumbv7em build, linked, never run: the check `link`), and the `<row>-hb<N>` and `<row>-fmathhost` rows (below).
# derived.mk holds their rules, written from cases/*.mk.
ALL_ROWS := $(shell python3 $(TESTS)/tools/cases.py --rows $(CASES))
# The host blocks of the derived `<row>-hb<N>` rows (tools/cases.py host_block_rows: a unit patch called in blocks of
# N frames, the markers patches/hostblock/<name>.host-blocks).
HOST_BLOCKS := $(shell python3 $(TESTS)/tools/cases.py --host-blocks $(CASES))
# The suffixes of the rows' outputs, <patch>-<suffix>.out: a patch's markers are prerequisites of each. The
# `<row>-fmathhost` rows (tools/cases.py fmath_host_rows) are the row's build with -fmath=host.
OUT_MODES := libpd pdlang hvcc hvcc-wasm32 hvcc-thumbv7em $(foreach b,$(HOST_BLOCKS),libpd-hb$(b) pdlang-hb$(b)) \
    libpd-fmathhost pdlang-fmathhost hvcc-fmathhost
GOLDENS := $(shell python3 $(TESTS)/tools/cases.py --goldens $(CASES))
# ROWS=<patterns> (the make command line; tests/Makefile passes it on): `check` and `golden` run only the rows whose
# name matches one of the space-separated shell patterns (`*`, `?`, `[...]`; `%` reads as `*`: tools/cases.py
# matching), and their goldens; a ROWS that matches no row is an error. Without ROWS, every row. `golden-wasm-check`
# takes the hvcc goldens of SEL_GOLDENS (below). The rules below are defined for every row (ALL_ROWS), so `try` takes
# any row whatever ROWS is.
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
family_patches = $(filter $(ROW_PATCHES),$(basename $(notdir $(wildcard $(TESTS)/patches/$(1)/*.pd))))

.PHONY: check golden golden-check golden-wasm-check validate $(ALL_ROWS)
.SILENT: $(ALL_ROWS)
.DELETE_ON_ERROR:

check: $(SEL_ROWS)
	@python3 $(TESTS)/tools/report.py results $(if $(ROWS),--match '$(ROWS)') $(CASES)

golden: $(SEL_GOLDENS)

golden-check: $(GOLDENS:.out=.verify)
	@echo "golden-check: $(words $(GOLDENS)) goldens rendered twice, identical"

validate:
	@python3 $(TESTS)/tools/validate.py $(TESTS)/deviations.tsv $(TESTS)/checks $(CASES)

# make try ROW=<row> CHECK="<check> [args]" [REF=<file>]: run one check on one row and print the result,
# without touching results/. REF defaults to the row's libpd golden; any .out file works (another mode's
# output, an hvcc golden). (Not GOLDEN: tests/Makefile's GOLDEN is the goldens' directory.)
PATCH = $(patsubst %-hvcc,%,$(patsubst %-libpd,%,$(patsubst %-pdlang,%,$(patsubst %-wasm32,%,$(patsubst \
    %-thumbv7em,%,$(patsubst %-fmathhost,%,$(firstword $(subst -hb, ,$(ROW)))))))))
REF ?= golden/libpd/$(PATCH).out
.PHONY: try
try: $(ROW).out $(REF)
	@RESULTS=- $(firstword $(CHECK)) $(ROW) $^ $(wordlist 2,99,$(CHECK))

$(ALL_ROWS): | results
results:
	@mkdir -p $@

# Tapped patches: the rows of cases/sigexpr.mk (the patches in patches/sigexpr/) print snapshot~ samples and have no
# dac~, so pdlang and the goldens (libpd's and hvcc's) all render a copy, tap/<patch>.pd, that tools/tap.py gives a dac~ on every
# outlet of every top-level expr~ / fexpr~ (it changes no print): the audio checks then see each expr~ output on every
# sample. The abstractions in patches/sigexpr/ (the files no row names) are copied beside the copies (pdlang and Pd
# look for an abstraction in the patch's own folder). patch_pd is the file a render reads: the tapped copy, the
# sound-file copy (below), else the patch ($<).
TAPPED := $(call family_patches,sigexpr)
TAP_ABS := $(addprefix tap/,$(filter-out $(addsuffix .pd,$(ROW_PATCHES)),$(notdir \
    $(wildcard $(TESTS)/patches/sigexpr/*.pd))))
patch_pd = $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$<))
$(TAP_ABS): tap/%: %
	@mkdir -p tap
	@cp $< $@
$(TAPPED:%=tap/%.pd): tap/%.pd: %.pd $(TESTS)/tools/tap.py $(TAP_ABS)
	@python3 $(TESTS)/tools/tap.py $< $@ > /dev/null
$(foreach p,$(TAPPED),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out): tap/$(p).pd))
# A golden, libpd's or hvcc's, depends on the patch, tap.py and the abstractions, not on the copy (order-only), so it
# survives make clean.
$(foreach p,$(TAPPED),$(eval golden/libpd/$(p).out golden/hvcc/$(p).out: $(TESTS)/tools/tap.py $(TAP_ABS:tap/%=%) \
    | tap/$(p).pd))
$(foreach p,$(TAPPED),$(eval golden/libpd/$(p).verify golden/hvcc/$(p).verify hvcc-wasm32/$(p).verify: | tap/$(p).pd))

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
$(foreach p,$(SOUNDED),$(eval golden/libpd/$(p).out: $(TESTS)/tools/gen_sounds.py | sf/$(p).pd snd/.made))
$(foreach p,$(SOUNDED),$(eval golden/libpd/$(p).verify: | sf/$(p).pd snd/.made))

# Host events: a patch's optional patches/<family>/<patch>.events (tests/events.h) is read by both renderers, so it
# is a prerequisite of the patch's golden and of each of its rows' outputs. patch_events is the file a render passes
# (empty for a patch without one).
EVENTS := $(wildcard $(TESTS)/patches/*/*.events)
patch_events = $(wildcard $(TESTS)/patches/*/$*.events)
$(foreach e,$(EVENTS),$(eval $(foreach g,libpd hvcc,golden/$(g)/$(basename $(notdir $(e))).out) \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch without host events whose plain receives the build must still expose (a receive that otherwise keeps a
# box off the run-time queue) has an empty marker patches/<family>/<patch>.receive-all: render.sh then builds it with
# --host-receive-all, as a patch with events. Only pdlang's side reads it, so it is a prerequisite of the rows'
# outputs, not of the golden. patch_receive_all is 1 for such a patch (empty otherwise).
RECEIVE_ALL_MARKERS := $(wildcard $(TESTS)/patches/*/*.receive-all)
patch_receive_all = $(if $(wildcard $(TESTS)/patches/*/$*.receive-all),1)
$(foreach e,$(RECEIVE_ALL_MARKERS),$(eval \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch whose classes come from descriptors pdlang does not build in (a class with no built-in descriptor, Pd's
# loop~ in patches/extpath/) has a marker patches/<family>/<patch>.ext-path holding one line, the descriptor folder
# relative to the repository root: render.sh then builds it with --ext-path=<that folder>. Only pdlang's side reads
# it (libpd carries the class itself), so it is a prerequisite of the rows' outputs, not of the golden.
# patch_ext_path is the folder for such a patch (empty otherwise).
EXT_PATH_MARKERS := $(wildcard $(TESTS)/patches/*/*.ext-path)
patch_ext_path = $(if $(wildcard $(TESTS)/patches/*/$*.ext-path),$(strip $(shell cat $(wildcard $(TESTS)/patches/*/$*.ext-path))))
$(foreach e,$(EXT_PATH_MARKERS),$(eval \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch whose checks need a sample rate other than SR (its timing is bound to the rate: p165k_sr's table of 441
# points is 10 ms at 44.1 kHz) has a marker patches/<family>/<patch>.sr holding one line, the rate in Hz: every render
# of the patch, its goldens and its rows' outputs alike, runs at that rate (FRAMES frames, as every patch), so the
# marker is a prerequisite of all of them. patch_sr is the rate a render of the patch uses.
SR_MARKERS := $(wildcard $(TESTS)/patches/*/*.sr)
patch_sr = $(if $(wildcard $(TESTS)/patches/*/$*.sr),$(strip $(shell cat $(wildcard $(TESTS)/patches/*/$*.sr))),$(SR))
$(foreach e,$(SR_MARKERS),$(eval golden/libpd/$(basename $(notdir $(e))).out golden/hvcc/$(basename $(notdir $(e))).out \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch whose checks need a render longer than FRAMES (a print that comes later: hvcc's test-metro.pd, run by
# hvcc's own test for 100 blocks of 1024 frames) has a marker patches/<family>/<patch>.frames holding one line, the
# number of frames: every render of the patch, its goldens and its rows' outputs alike, is that long, so the marker
# is a prerequisite of all of them. patch_frames is the length a render of the patch uses.
FRAMES_MARKERS := $(wildcard $(TESTS)/patches/*/*.frames)
patch_frames = $(if $(wildcard $(TESTS)/patches/*/$*.frames),$(strip $(shell cat $(wildcard $(TESTS)/patches/*/$*.frames))),$(FRAMES))
$(foreach e,$(FRAMES_MARKERS),$(eval golden/libpd/$(basename $(notdir $(e))).out golden/hvcc/$(basename $(notdir $(e))).out \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch whose host sends its checks judge (a MIDI output object, an `s NAME @hv_param`: patches/hvmidi/) has an
# empty marker patches/<family>/<patch>.host-sends: both its hvcc golden's render (oracle/hvcc_render.sh, hvcc's send
# hook) and its rows' (render.sh, pdlang_host_send) then write each host send as a trace line. Only an hvcc-golden
# patch has one (make validate), so it is a prerequisite of the hvcc golden and of the rows' outputs.
# patch_host_sends is 1 for such a patch (empty otherwise).
HOST_SENDS_MARKERS := $(wildcard $(TESTS)/patches/*/*.host-sends)
patch_host_sends = $(if $(wildcard $(TESTS)/patches/*/$*.host-sends),1)
$(foreach e,$(HOST_SENDS_MARKERS),$(eval golden/hvcc/$(basename $(notdir $(e))).out \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# A patch whose host-parameter descriptor a `param-info` check judges (patches/hvparam/) has an empty marker
# patches/<family>/<patch>.param-info: its hvcc golden's renders (oracle/hvcc_render.sh) then also write hvcc's
# descriptor, golden/hvcc/<patch>.info, and its rows' renders (render.sh) pdlang's, <row>.info (the module's
# pdlang_param_info, native and wasm32) and <row>.devinfo (`pdlang dev param-info`). Only an hvcc-golden patch has
# one (make validate), so it is a prerequisite of the hvcc golden and of the rows' outputs. patch_param_info is 1 for
# such a patch (empty otherwise).
PARAM_INFO_MARKERS := $(wildcard $(TESTS)/patches/*/*.param-info)
patch_param_info = $(if $(wildcard $(TESTS)/patches/*/$*.param-info),1)
$(foreach e,$(PARAM_INFO_MARKERS),$(eval golden/hvcc/$(basename $(notdir $(e))).out \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))

# hvcc goldens: a -hvcc row whose prerequisite is golden/hvcc/<patch>.out is judged against mainline hvcc's own C
# (the hvcc oracle below) instead of the libpd golden. Its patch is then built with --host-receive-all, as every hvcc
# parity run builds (decision D102); a -hvcc row against the libpd golden keeps the build it had. patch_hvcc_ref is 1
# for such a patch (empty otherwise). The switch is read from the patch's row file, so the row's output depends on it.
HVCC_REF := $(patsubst golden/hvcc/%.out,%,$(filter golden/hvcc/%,$(GOLDENS)))
patch_hvcc_ref = $(if $(filter $*,$(HVCC_REF)),1)
patch_family = $(notdir $(patsubst %/,%,$(dir $(firstword $(wildcard $(TESTS)/patches/*/$(1).pd)))))
$(foreach p,$(HVCC_REF),$(eval $(p)-hvcc.out $(p)-hvcc-wasm32.out $(p)-hvcc-thumbv7em.out $(p)-hvcc-fmathhost.out: \
    $(TESTS)/cases/$(call patch_family,$(p)).mk))

# pdlang side: compile in the mode the name ends with, link with the suite's host (built for the row's target),
# render (tools/render.sh; a thumbv7em build is linked only).
HOST_SRC := $(TESTS)/host.c $(TESTS)/input.h $(TESTS)/events.h
host.o: $(HOST_SRC)
	$(CC) -O2 -Wall -c $< -o $@
host-wasm32.o: $(HOST_SRC)
	$(WASM_CC) -O2 -Wall -c $< -o $@
host-thumbv7em.o: $(HOST_SRC)
	$(ARM_CC) -O2 -Wall -c $< -o $@

render_env = RECEIVE_ALL=$(patch_receive_all) EXT_PATH=$(patch_ext_path) SR=$(patch_sr) FRAMES=$(patch_frames) \
    HOST_SENDS=$(patch_host_sends) PARAM_INFO=$(patch_param_info)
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
# A derived `<row>-hb<N>` row (tools/cases.py host_block_rows): the row's build, the host calling in blocks of N frames.
define host_block_rules
%-libpd-hb$(1).out: %.pd $$(PDLANG_BIN) host.o
	@$$(render_env) HOST_BLOCK=$(1) sh $$(TESTS)/tools/render.sh libpd $$(patch_pd) $$@ $$(patch_events)
%-pdlang-hb$(1).out: %.pd $$(PDLANG_BIN) host.o
	@$$(render_env) HOST_BLOCK=$(1) sh $$(TESTS)/tools/render.sh pdlang $$(patch_pd) $$@ $$(patch_events)
endef
$(foreach b,$(HOST_BLOCKS),$(eval $(call host_block_rules,$(b))))
# A derived `<row>-fmathhost` row (tools/cases.py fmath_host_rows): the row's build with -fmath=host, linked with the
# libm map (each pdlang_* import its libm function), so it renders the row's own output byte for byte. Its `nolibm`
# check reads the undefined symbols of both builds (<row>.undef, render.sh), so the patch's marker
# patches/<family>/<patch>.fmath-host is a prerequisite of all its outputs: a row rendered before the marker came is
# rendered again.
FMATH_MARKERS := $(wildcard $(TESTS)/patches/*/*.fmath-host)
$(foreach e,$(FMATH_MARKERS),$(eval \
    $(foreach m,$(OUT_MODES),$(basename $(notdir $(e)))-$(m).out): $(e)))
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

# Goldens: vanilla Pd through libpd.
libpd_render: $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h $(LIBPD)/lib/libpd.a
	$(CC) -O2 -Wall -I$(LIBPD)/include/libpd $< $(LIBPD)/lib/libpd.a -lm -lpthread -ldl -o $@

# The oracle binary is rebuilt with the build directory, so it is order-only: a golden depends on what decides its
# content (the patch, libpd and the oracle's source), and survives make clean. Each golden is rendered twice when it
# is made and kept only if both renders are byte for byte equal (audio and trace); otherwise neither file is left.
golden/libpd/%.out: %.pd $(LIBPD)/lib/libpd.a $(TESTS)/oracle/libpd_render.c $(TESTS)/input.h $(TESTS)/events.h | libpd_render
	@mkdir -p $(dir $@)
	@./libpd_render $(patch_pd) $@ $(@:.out=.trace) $(patch_sr) $(patch_frames) $(patch_events)
	@./libpd_render $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(patch_sr) $(patch_frames) $(patch_events)
	@if ! cmp -s $@ $(@:.out=.out2); then echo "golden: $@: audio differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@if ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then echo "golden: $(@:.out=.trace): trace differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2); exit 1; fi
	@rm -f $(@:.out=.out2) $(@:.out=.trace2)

# The goldens of a derived `<row>-hb<N>` row whose patch has host events or an adc~ (tools/cases.py host_block_rows):
# Pd's buffered render at host block N (libpd_render --host-block N), computed ahead (golden/libpd-hb<N>/) or, for an
# adc~, with its input 64 frames late (golden/libpd-hb<N>-in/, --in). Rendered twice and kept only when both agree,
# as a libpd golden; golden-check renders each again.
define host_block_goldens
golden/libpd-hb$(1)$(2)/%.out: %.pd $$(LIBPD)/lib/libpd.a $$(TESTS)/oracle/libpd_render.c $$(TESTS)/input.h \
    $$(TESTS)/events.h | libpd_render
	@mkdir -p $$(dir $$@)
	@./libpd_render --host-block $(1) $(3) $$(patch_pd) $$@ $$(@:.out=.trace) $$(patch_sr) $$(patch_frames) $$(patch_events)
	@./libpd_render --host-block $(1) $(3) $$(patch_pd) $$(@:.out=.out2) $$(@:.out=.trace2) $$(patch_sr) \
	    $$(patch_frames) $$(patch_events)
	@if ! cmp -s $$@ $$(@:.out=.out2) || ! cmp -s $$(@:.out=.trace) $$(@:.out=.trace2); then \
	  echo "golden: $$@: a second render differs"; \
	  rm -f $$@ $$(@:.out=.trace) $$(@:.out=.out2) $$(@:.out=.trace2); exit 1; fi
	@rm -f $$(@:.out=.out2) $$(@:.out=.trace2)
golden/libpd-hb$(1)$(2)/%.verify: golden/libpd-hb$(1)$(2)/%.out %.pd | libpd_render
	@./libpd_render --host-block $(1) $(3) $$(word 2,$$^) $$(@:.verify=.out2) $$(@:.verify=.trace2) $$(patch_sr) \
	    $$(patch_frames) $$(patch_events)
	@cmp -s $$< $$(@:.verify=.out2) && cmp -s $$(<:.out=.trace) $$(@:.verify=.trace2) || \
	    { echo "golden-check: $$<: a second render differs"; exit 1; }
endef
$(foreach b,$(HOST_BLOCKS),$(eval $(call host_block_goldens,$(b),,))$(eval $(call host_block_goldens,$(b),-in,--in)))
$(foreach e,$(EVENTS),$(eval $(foreach b,$(HOST_BLOCKS),golden/libpd-hb$(b)/$(basename $(notdir $(e))).out \
    golden/libpd-hb$(b)-in/$(basename $(notdir $(e))).out): $(e)))

# A manual re-check of every existing golden (e.g. after a CI image change): a second render, compared byte for byte
# (audio and trace). Never a file, so always run.
golden/libpd/%.verify: golden/libpd/%.out %.pd | libpd_render
	@./libpd_render $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$(word 2,$^))) $(@:.verify=.out2) $(@:.verify=.trace2) $(patch_sr) $(patch_frames) $(patch_events)
	@cmp -s $< $(@:.verify=.out2) || { echo "golden-check: $<: audio differs on a second render"; exit 1; }
	@cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || { echo "golden-check: $(<:.out=.trace): trace differs on a second render"; exit 1; }

# hvcc goldens: mainline hvcc's own C. tests/oracle/hvcc_render.sh runs hvcc on the patch (tests/oracle/hvcc_gen.py,
# with the hvcc venv's Python, $PDLANG_HVCC_PY), builds its C with the host tests/oracle/hvcc_render.c in
# hvcc/<patch>/<n>/ and renders: the format, FRAMES, rate, input and host events of libpd_render. A golden depends
# on the patch, the oracle's files and hvcc's own (the checkout at $PDLANG_HVCC_SRC). Each render is a separate hvcc
# build (hvcc gives every object a fresh random id per build): the golden is rendered twice and kept only if both
# renders are byte for byte equal, as a libpd golden. The hvcc reference store (harness/refcache.py) is not used.
HVCC_ORACLE := $(TESTS)/oracle/hvcc_render.c $(TESTS)/oracle/hvcc_render.sh $(TESTS)/oracle/hvcc_gen.py \
    $(TESTS)/oracle/hvcc_meta.py $(TESTS)/input.h $(TESTS)/events.h
HVCC_FILES := $(if $(HVCC_REF),$(if $(PDLANG_HVCC_SRC),$(shell find $(PDLANG_HVCC_SRC)/hvcc -type f \
    -not -path '*/__pycache__/*' 2> /dev/null)))
hvcc_render = HOST_SENDS=$(patch_host_sends) sh $(TESTS)/oracle/hvcc_render.sh
# $(call hvcc_info,<path>): the PARAM_INFO setting of an hvcc render whose descriptor goes to <path> (a patch with a
# .param-info marker; empty otherwise, so no descriptor is written).
hvcc_info = PARAM_INFO=$(if $(patch_param_info),$(1))
golden/hvcc/%.out: %.pd $(HVCC_ORACLE) $(HVCC_FILES)
	@mkdir -p $(dir $@)
	@$(call hvcc_info,$(@:.out=.info)) $(hvcc_render) $(patch_pd) $@ $(@:.out=.trace) $(patch_sr) $(patch_frames) \
	    hvcc/$*/1 $(patch_events)
	@$(call hvcc_info,$(@:.out=.info2)) $(hvcc_render) $(patch_pd) $(@:.out=.out2) $(@:.out=.trace2) $(patch_sr) \
	    $(patch_frames) hvcc/$*/2 $(patch_events)
	@if ! cmp -s $@ $(@:.out=.out2); then echo "golden: $@: audio differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info) $(@:.out=.info2); exit 1; fi
	@if ! cmp -s $(@:.out=.trace) $(@:.out=.trace2); then echo "golden: $(@:.out=.trace): trace differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info) $(@:.out=.info2); exit 1; fi
	@if [ -n "$(patch_param_info)" ] && ! cmp -s $(@:.out=.info) $(@:.out=.info2); then \
	  echo "golden: $(@:.out=.info): descriptor differs on a second render"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info) $(@:.out=.info2); exit 1; fi
	@rm -f $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info2)

golden/hvcc/%.verify: golden/hvcc/%.out %.pd
	@$(call hvcc_info,$(@:.verify=.info2)) $(hvcc_render) $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$(word 2,$^))) $(@:.verify=.out2) $(@:.verify=.trace2) $(patch_sr) $(patch_frames) hvcc/$*/v $(patch_events)
	@cmp -s $< $(@:.verify=.out2) || { echo "golden-check: $<: audio differs on a second render"; exit 1; }
	@cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || { echo "golden-check: $(<:.out=.trace): trace differs on a second render"; exit 1; }
	@[ -z "$(patch_param_info)" ] || cmp -s $(<:.out=.info) $(@:.verify=.info2) || \
	    { echo "golden-check: $(<:.out=.info): descriptor differs on a second render"; exit 1; }

# The wasm oracle (decision D54) for the hvcc goldens: hvcc's C built with emscripten and run under wasmtime
# (hvcc_render.sh with HVCC_TARGET=wasm32) into hvcc-wasm32/<patch>.out (+ .trace), compared with the native golden
# the patch's wasm32 rows are judged against (below): the audio as the `exact` check compares it and the trace as the
# `trace` check does (a NaN sample equals any NaN sample, a NaN atom any NaN atom, C1: hvcc's emcc build gives some
# NaNs the other sign). Manual, as golden-check: `make golden-wasm-check`.
#
# A patch with a marker patches/<family>/<patch>.wasm-golden is one whose emcc build hvcc renders otherwise than its
# native build (a libm result: wasm's libm and glibc's part on its input). Its wasm32 row is then judged against
# golden/hvcc-wasm32/<patch>.out (+ .trace, .info), hvcc's emcc build's own render (tools/cases.py derived_rows), made
# as the other goldens are, rendered twice and kept only when both renders are identical; it depends on the native
# golden, so it is made again whenever that is. Its golden-wasm-check compares a third emcc render with it.
#
# With ROWS, golden-wasm-check verifies only the hvcc goldens of the rows ROWS selects (SEL_GOLDENS: those under
# golden/hvcc/), and a ROWS that selects none is an error; without ROWS, every hvcc golden (HVCC_REF).
WASM_GOLDEN := $(basename $(notdir $(wildcard $(TESTS)/patches/*/*.wasm-golden)))
patch_wasm_golden = $(filter $*,$(WASM_GOLDEN))
WASM_CHECK := $(patsubst golden/hvcc/%.out,%,$(filter golden/hvcc/%,$(SEL_GOLDENS)))
ifneq ($(ROWS),)
ifneq ($(filter golden-wasm-check,$(MAKECMDGOALS)),)
ifeq ($(WASM_CHECK),)
$(error ROWS='$(ROWS)' selects no row judged against an hvcc golden (golden/hvcc/))
endif
endif
endif
golden-wasm-check: $(WASM_CHECK:%=hvcc-wasm32/%.verify)
	@echo "golden-wasm-check: $(words $(WASM_CHECK)) hvcc goldens, each reproduced by hvcc's emcc build under wasmtime" \
	    "($(words $(filter $(WASM_CHECK),$(WASM_GOLDEN))) of them by its own emcc golden)"
$(foreach p,$(WASM_GOLDEN),$(eval hvcc-wasm32/$(p).verify: golden/hvcc-wasm32/$(p).out))
hvcc-wasm32/%.verify: golden/hvcc/%.out %.pd
	@mkdir -p hvcc-wasm32
	@HVCC_TARGET=wasm32 $(call hvcc_info,$(@:.verify=.info)) $(hvcc_render) $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$(word 2,$^))) $(@:.verify=.out) $(@:.verify=.trace) $(patch_sr) $(patch_frames) hvcc/$*/w $(patch_events)
	@g=$(if $(patch_wasm_golden),golden/hvcc-wasm32/$*.out,$<); \
	  RESULTS=- $(TESTS)/checks/exact $* $(@:.verify=.out) $$g | grep -q ': PASS ' || { echo "golden-wasm-check: $$g: audio differs from hvcc's emcc build"; exit 1; }; \
	  RESULTS=- $(TESTS)/checks/trace $* $(@:.verify=.out) $$g | grep -q ': PASS ' || { echo "golden-wasm-check: $${g%.out}.trace: trace differs from hvcc's emcc build"; exit 1; }; \
	  [ -z "$(patch_param_info)" ] || cmp -s $${g%.out}.info $(@:.verify=.info) || \
	    { echo "golden-wasm-check: $${g%.out}.info: descriptor differs from hvcc's emcc build"; exit 1; }

# The patch file these renders read: the tapped or sound-file copy, else the patch (the rules' second prerequisite).
golden_pd = $(if $(filter $*,$(TAPPED)),tap/$*.pd,$(if $(filter $*,$(SOUNDED)),sf/$*.pd,$(word 2,$^)))
golden/hvcc-wasm32/%.out: golden/hvcc/%.out %.pd $(HVCC_ORACLE) $(HVCC_FILES)
	@mkdir -p $(dir $@)
	@HVCC_TARGET=wasm32 $(call hvcc_info,$(@:.out=.info)) $(hvcc_render) $(golden_pd) $@ $(@:.out=.trace) $(patch_sr) \
	    $(patch_frames) hvcc/$*/w1 $(patch_events)
	@HVCC_TARGET=wasm32 $(call hvcc_info,$(@:.out=.info2)) $(hvcc_render) $(golden_pd) $(@:.out=.out2) $(@:.out=.trace2) \
	    $(patch_sr) $(patch_frames) hvcc/$*/w2 $(patch_events)
	@if ! cmp -s $@ $(@:.out=.out2) || ! cmp -s $(@:.out=.trace) $(@:.out=.trace2) || \
	  { [ -n "$(patch_param_info)" ] && ! cmp -s $(@:.out=.info) $(@:.out=.info2); }; then \
	  echo "golden: $@: a second emcc render differs"; \
	  rm -f $@ $(@:.out=.trace) $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info) $(@:.out=.info2); exit 1; fi
	@rm -f $(@:.out=.out2) $(@:.out=.trace2) $(@:.out=.info2)

golden/hvcc-wasm32/%.verify: golden/hvcc-wasm32/%.out %.pd
	@HVCC_TARGET=wasm32 $(call hvcc_info,$(@:.verify=.info2)) $(hvcc_render) $(golden_pd) $(@:.verify=.out2) \
	    $(@:.verify=.trace2) $(patch_sr) $(patch_frames) hvcc/$*/wv $(patch_events)
	@cmp -s $< $(@:.verify=.out2) && cmp -s $(<:.out=.trace) $(@:.verify=.trace2) || \
	    { echo "golden-check: $<: a second emcc render differs"; exit 1; }
	@[ -z "$(patch_param_info)" ] || cmp -s $(<:.out=.info) $(@:.verify=.info2) || \
	    { echo "golden-check: $(<:.out=.info): descriptor differs on a second emcc render"; exit 1; }

# Each row's own output is a prerequisite besides the golden its rule names. make's $^ lists the golden first
# (the prerequisites of the rule with the recipe come first); the checks put <row>.out first (checks/_dsp.py args).
$(foreach r,$(ALL_ROWS),$(eval $(r): $(r).out))
include $(CASES)
# The derived rows' rules (above), written from cases/*.mk and the markers that derive rows (.wasm-golden,
# .host-blocks, .fmath-host); make remakes this file when they change and restarts.
derived.mk: $(CASES) $(TESTS)/tools/cases.py $(wildcard $(TESTS)/patches/*/*.wasm-golden \
    $(TESTS)/patches/*/*.host-blocks $(TESTS)/patches/*/*.fmath-host)
	@python3 $(TESTS)/tools/cases.py --derived-mk $(CASES) > $@.tmp && mv $@.tmp $@
include derived.mk

# Abstractions: a row's output and its goldens depend on its patch and on every abstraction file the patch loads,
# directly or through another abstraction (tools/absdeps.py: each `#X obj` class found as `<class>.pd` in the folder
# of the file holding the box, the root patch's `declare -path` folders, then the root patch's folder; a link to
# patches/shared/ by its path in the family folder). absdeps.mk holds `absdeps.<patch> := <file>...` for each row's
# patch that loads one, and ABS_PATCHES; a patch that loads none gets no prerequisite. The file is written again when
# a row file, absdeps.py or any .pd of patches/ changes, so a row built while an abstraction was missing (pdlang
# refuses the patch) is built again once the file comes: the new file is newer than the row's output. make validate
# fails on such a missing abstraction (absdeps.problems).
absdeps.mk: $(CASES) $(TESTS)/tools/absdeps.py $(TESTS)/tools/cases.py $(wildcard $(TESTS)/patches/*/*.pd \
    $(TESTS)/patches/*/*/*.pd)
	@python3 $(TESTS)/tools/absdeps.py --mk $(CASES) > $@.tmp && mv $@.tmp $@
include absdeps.mk
ABS_GOLDENS := libpd hvcc hvcc-wasm32 $(foreach b,$(HOST_BLOCKS),libpd-hb$(b) libpd-hb$(b)-in)
$(foreach p,$(ABS_PATCHES),$(eval $(foreach m,$(OUT_MODES),$(p)-$(m).out) \
    $(foreach g,$(ABS_GOLDENS),golden/$(g)/$(p).out): $(absdeps.$(p))))
