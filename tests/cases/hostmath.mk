# The maths objects and kernels `-fmath=host` changes (docs/USER-GUIDE.md "Maths from the host"), in every mode: the
# signal maths objects (phm_acoustic), the signal and the control `expr` with every transcendental function Pd's expr
# has (phm_exprsig, phm_exprctl, which also has the control maths objects), and osc~, cos~ and the filters whose
# coefficients take maths (phm_filters). Each patch is written by tests/tools/mkprobe.py from a spec kept outside this
# repository; its `$v1` / `$f1` are unescaped, as hvcc reads them (hvcc's C keeps the backslash of `\$v1`) and Pd reads
# both forms.
#
# Each patch has a FMATH_HOST argument, so each row below also runs as `<row>-fmathhost` (tools/cases.py
# fmath_host_rows): the row's build with -fmath=host, linked with the libm map examples/host-c/hostmath_libm.c,
# judged against the row's own render byte for byte (`exact`, `trace`) and by `nolibm` (no transcendental libm call
# left, a pdlang_* import for each one the row's build makes). In libpd / pdlang mode phm_filters calls no libm
# function (Pd's bp~ takes its cosine from a polynomial), so its rows there have nothing to replace.
#
# The pd modes vs libpd: phm_filters is exact; the other three are held below exact at their measured SNR less 0.1 dB
# (ulp-level sample differences, their reasons in deviations.tsv). hvcc mode vs hvcc's own
# C: every patch exact; hvcc's emcc build of the two expr patches parts from its native build by an ulp of
# wasi-libc's float maths, so their wasm32 rows are judged against it (WASM_GOLDEN).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
WASM_GOLDEN.phm_exprctl := 1
WASM_GOLDEN.phm_exprsig := 1
FMATH_HOST.phm_acoustic := exact trace nolibm
FMATH_HOST.phm_exprctl := exact trace nolibm
FMATH_HOST.phm_exprsig := exact trace nolibm
FMATH_HOST.phm_filters := exact trace nolibm

phm_acoustic-libpd phm_acoustic-pdlang: golden/libpd/phm_acoustic.out
	snr $@ $^ 150.14
	trace $@ $^

phm_acoustic-hvcc: golden/hvcc/phm_acoustic.out
	exact $@ $^
	trace $@ $^

phm_exprctl-libpd phm_exprctl-pdlang: golden/libpd/phm_exprctl.out
	snr $@ $^ 153.15
	trace $@ $^

phm_exprctl-hvcc: golden/hvcc/phm_exprctl.out
	exact $@ $^
	trace $@ $^

phm_exprsig-libpd phm_exprsig-pdlang: golden/libpd/phm_exprsig.out
	snr $@ $^ 145.51
	trace $@ $^

phm_exprsig-hvcc: golden/hvcc/phm_exprsig.out
	exact $@ $^
	trace $@ $^

phm_filters-libpd phm_filters-pdlang: golden/libpd/phm_filters.out
	exact $@ $^
	trace $@ $^

phm_filters-hvcc: golden/hvcc/phm_filters.out
	exact $@ $^
	trace $@ $^
