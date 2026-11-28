# Signal expr~ in libpd and pdlang mode (Pd's x_vexp semantics: docs/DESIGN-parser.md section 3.7). Every patch runs
# from its own loadbang and prints snapshot~ samples of its expr~ outputs; none has a dac~ of its own, so each is
# rendered from a tapped copy (rules.mk, tools/tap.py: a dac~ on every outlet of every top-level expr~ / fexpr~), and
# `exact` / `snr` hold each expr~ output on every sample while `trace` holds the prints.

# hvcc's tests/pd/signal_expr patches, verbatim (tests/PROVENANCE), with the abstractions t_delays.pd /
# t_delays_long.pd they name; test-var-types is left out (hvcc's test skips it). One expr~ operator or function each.
sigexpr-test-abs-libpd sigexpr-test-abs-pdlang: golden/libpd/sigexpr-test-abs.out
	exact $@ $^
	trace $@ $^

sigexpr-test-add-libpd sigexpr-test-add-pdlang: golden/libpd/sigexpr-test-add.out
	exact $@ $^
	trace $@ $^

sigexpr-test-add-sub-libpd sigexpr-test-add-sub-pdlang: golden/libpd/sigexpr-test-add-sub.out
	exact $@ $^
	trace $@ $^

sigexpr-test-atan2-libpd sigexpr-test-atan2-pdlang: golden/libpd/sigexpr-test-atan2.out
	exact $@ $^
	trace $@ $^

sigexpr-test-bit-and-libpd sigexpr-test-bit-and-pdlang: golden/libpd/sigexpr-test-bit-and.out
	exact $@ $^
	trace $@ $^

sigexpr-test-bit-or-libpd sigexpr-test-bit-or-pdlang: golden/libpd/sigexpr-test-bit-or.out
	exact $@ $^
	trace $@ $^

sigexpr-test-cbrt-libpd sigexpr-test-cbrt-pdlang: golden/libpd/sigexpr-test-cbrt.out
	snr $@ $^ 142.2
	trace-value $@ $^ 1e-5

sigexpr-test-ceil-floor-libpd sigexpr-test-ceil-floor-pdlang: golden/libpd/sigexpr-test-ceil-floor.out
	exact $@ $^
	trace $@ $^

sigexpr-test-complex-expr1-libpd sigexpr-test-complex-expr1-pdlang: golden/libpd/sigexpr-test-complex-expr1.out
	exact $@ $^
	trace $@ $^

sigexpr-test-copysign-libpd sigexpr-test-copysign-pdlang: golden/libpd/sigexpr-test-copysign.out
	exact $@ $^
	trace $@ $^

sigexpr-test-cos-acos-cosh-acosh-libpd sigexpr-test-cos-acos-cosh-acosh-pdlang: golden/libpd/sigexpr-test-cos-acos-cosh-acosh.out
	exact $@ $^
	trace $@ $^

sigexpr-test-div-libpd sigexpr-test-div-pdlang: golden/libpd/sigexpr-test-div.out
	exact $@ $^
	trace-except $@ $^ "^expr~ divide by zero detected"

sigexpr-test-eq-neq-libpd sigexpr-test-eq-neq-pdlang: golden/libpd/sigexpr-test-eq-neq.out
	exact $@ $^
	trace $@ $^

sigexpr-test-erf-erfc-libpd sigexpr-test-erf-erfc-pdlang: golden/libpd/sigexpr-test-erf-erfc.out
	exact $@ $^
	trace $@ $^

sigexpr-test-exc-or-libpd sigexpr-test-exc-or-pdlang: golden/libpd/sigexpr-test-exc-or.out
	exact $@ $^
	trace $@ $^

sigexpr-test-exp-libpd sigexpr-test-exp-pdlang: golden/libpd/sigexpr-test-exp.out
	snr $@ $^ 219.05
	trace $@ $^

sigexpr-test-expm1-libpd sigexpr-test-expm1-pdlang: golden/libpd/sigexpr-test-expm1.out
	snr $@ $^ 146.72
	trace $@ $^

sigexpr-test-fact-libpd sigexpr-test-fact-pdlang: golden/libpd/sigexpr-test-fact.out
	exact $@ $^
	trace $@ $^

sigexpr-test-finite-libpd sigexpr-test-finite-pdlang: golden/libpd/sigexpr-test-finite.out
	exact $@ $^
	trace $@ $^

sigexpr-test-float-libpd sigexpr-test-float-pdlang: golden/libpd/sigexpr-test-float.out
	exact $@ $^
	trace $@ $^

sigexpr-test-if-libpd sigexpr-test-if-pdlang: golden/libpd/sigexpr-test-if.out
	exact $@ $^
	trace $@ $^

sigexpr-test-if2-libpd sigexpr-test-if2-pdlang: golden/libpd/sigexpr-test-if2.out
	exact $@ $^
	trace $@ $^

sigexpr-test-imodf-libpd sigexpr-test-imodf-pdlang: golden/libpd/sigexpr-test-imodf.out
	exact $@ $^
	trace $@ $^

sigexpr-test-int-libpd sigexpr-test-int-pdlang: golden/libpd/sigexpr-test-int.out
	exact $@ $^
	trace $@ $^

sigexpr-test-isinf-libpd sigexpr-test-isinf-pdlang: golden/libpd/sigexpr-test-isinf.out
	exact $@ $^
	trace $@ $^

sigexpr-test-isnan-libpd sigexpr-test-isnan-pdlang: golden/libpd/sigexpr-test-isnan.out
	exact $@ $^
	trace $@ $^

sigexpr-test-ldexp-libpd sigexpr-test-ldexp-pdlang: golden/libpd/sigexpr-test-ldexp.out
	exact $@ $^
	trace $@ $^

sigexpr-test-ln-log-libpd sigexpr-test-ln-log-pdlang: golden/libpd/sigexpr-test-ln-log.out
	exact $@ $^
	trace $@ $^

sigexpr-test-log-and-libpd sigexpr-test-log-and-pdlang: golden/libpd/sigexpr-test-log-and.out
	exact $@ $^
	trace $@ $^

sigexpr-test-log-or-libpd sigexpr-test-log-or-pdlang: golden/libpd/sigexpr-test-log-or.out
	exact $@ $^
	trace $@ $^

sigexpr-test-log10-libpd sigexpr-test-log10-pdlang: golden/libpd/sigexpr-test-log10.out
	snr $@ $^ 159.59
	trace $@ $^

sigexpr-test-log1p-libpd sigexpr-test-log1p-pdlang: golden/libpd/sigexpr-test-log1p.out
	exact $@ $^
	trace $@ $^

sigexpr-test-lt-gt-libpd sigexpr-test-lt-gt-pdlang: golden/libpd/sigexpr-test-lt-gt.out
	exact $@ $^
	trace $@ $^

sigexpr-test-lte-gte-libpd sigexpr-test-lte-gte-pdlang: golden/libpd/sigexpr-test-lte-gte.out
	exact $@ $^
	trace $@ $^

sigexpr-test-min-max-libpd sigexpr-test-min-max-pdlang: golden/libpd/sigexpr-test-min-max.out
	exact $@ $^
	trace $@ $^

sigexpr-test-modf-libpd sigexpr-test-modf-pdlang: golden/libpd/sigexpr-test-modf.out
	exact $@ $^
	trace $@ $^

sigexpr-test-modulo-libpd sigexpr-test-modulo-pdlang: golden/libpd/sigexpr-test-modulo.out
	exact $@ $^
	trace $@ $^

sigexpr-test-mult-libpd sigexpr-test-mult-pdlang: golden/libpd/sigexpr-test-mult.out
	exact $@ $^
	trace $@ $^

sigexpr-test-multi-line-libpd sigexpr-test-multi-line-pdlang: golden/libpd/sigexpr-test-multi-line.out
	exact $@ $^
	trace $@ $^

sigexpr-test-pow-libpd sigexpr-test-pow-pdlang: golden/libpd/sigexpr-test-pow.out
	exact $@ $^
	trace $@ $^

sigexpr-test-remainder-fmod-libpd sigexpr-test-remainder-fmod-pdlang: golden/libpd/sigexpr-test-remainder-fmod.out
	exact $@ $^
	trace $@ $^

sigexpr-test-rint-libpd sigexpr-test-rint-pdlang: golden/libpd/sigexpr-test-rint.out
	exact $@ $^
	trace $@ $^

sigexpr-test-shift-libpd sigexpr-test-shift-pdlang: golden/libpd/sigexpr-test-shift.out
	exact $@ $^
	trace $@ $^

sigexpr-test-sin-asin-sinh-asinh-libpd sigexpr-test-sin-asin-sinh-asinh-pdlang: golden/libpd/sigexpr-test-sin-asin-sinh-asinh.out
	exact $@ $^
	trace $@ $^

sigexpr-test-sqrt-libpd sigexpr-test-sqrt-pdlang: golden/libpd/sigexpr-test-sqrt.out
	snr $@ $^ 159.45
	trace $@ $^

sigexpr-test-tan-atan-tanh-atanh-libpd sigexpr-test-tan-atan-tanh-atanh-pdlang: golden/libpd/sigexpr-test-tan-atan-tanh-atanh.out
	exact $@ $^
	trace-value $@ $^ 1e-5

sigexpr-test-unary-neg-libpd sigexpr-test-unary-neg-pdlang: golden/libpd/sigexpr-test-unary-neg.out
	exact $@ $^
	trace $@ $^

sigexpr-test-unary-not-libpd sigexpr-test-unary-not-pdlang: golden/libpd/sigexpr-test-unary-not.out
	exact $@ $^
	trace $@ $^

sigexpr-test-unary-tilde-libpd sigexpr-test-unary-tilde-pdlang: golden/libpd/sigexpr-test-unary-tilde.out
	exact $@ $^
	trace $@ $^

# Hand-written probes: NaN, scalar-only, integer, if, functions, division by zero, several outlets, aliases.
p141a_nan-libpd p141a_nan-pdlang: golden/libpd/p141a_nan.out
	exact $@ $^
	trace $@ $^

p141b_scalar-libpd p141b_scalar-pdlang: golden/libpd/p141b_scalar.out
	exact $@ $^
	trace $@ $^

p141c_int-libpd p141c_int-pdlang: golden/libpd/p141c_int.out
	exact $@ $^
	trace $@ $^

p141d_if-libpd p141d_if-pdlang: golden/libpd/p141d_if.out
	exact $@ $^
	trace $@ $^

p141e_fn-libpd p141e_fn-pdlang: golden/libpd/p141e_fn.out
	exact $@ $^
	trace $@ $^

p141f_dz-libpd p141f_dz-pdlang: golden/libpd/p141f_dz.out
	exact $@ $^
	trace-except $@ $^ "^expr~ divide by zero detected"

p141g_multi-libpd p141g_multi-pdlang: golden/libpd/p141g_multi.out
	exact $@ $^
	trace $@ $^

p141h_alias-libpd p141h_alias-pdlang: golden/libpd/p141h_alias.out
	exact $@ $^
	trace $@ $^
