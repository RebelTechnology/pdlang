# Control expr in libpd and pdlang mode (Pd's x_vexp semantics: docs/DESIGN-parser.md section 3.7) and, at the end,
# in hvcc mode vs hvcc's own C (section 3.4). Every patch runs from its own loadbang and prints each expr's outlets;
# control expr has no signal output, so `exact` holds the audio silent and `trace` holds the prints.

# hvcc's tests/pd/control_expr patches, verbatim (tests/PROVENANCE): one expr operator or function each.
ctlexpr-test-abs-libpd ctlexpr-test-abs-pdlang: golden/libpd/ctlexpr-test-abs.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-add-sub-libpd ctlexpr-test-add-sub-pdlang: golden/libpd/ctlexpr-test-add-sub.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-atan2-libpd ctlexpr-test-atan2-pdlang: golden/libpd/ctlexpr-test-atan2.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-bit-and-libpd ctlexpr-test-bit-and-pdlang: golden/libpd/ctlexpr-test-bit-and.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-bit-or-libpd ctlexpr-test-bit-or-pdlang: golden/libpd/ctlexpr-test-bit-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-cbrt-libpd ctlexpr-test-cbrt-pdlang: golden/libpd/ctlexpr-test-cbrt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ceil-floor-libpd ctlexpr-test-ceil-floor-pdlang: golden/libpd/ctlexpr-test-ceil-floor.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-complex-expr1-libpd ctlexpr-test-complex-expr1-pdlang: golden/libpd/ctlexpr-test-complex-expr1.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-copysign-libpd ctlexpr-test-copysign-pdlang: golden/libpd/ctlexpr-test-copysign.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-cos-acos-cosh-acosh-libpd ctlexpr-test-cos-acos-cosh-acosh-pdlang: golden/libpd/ctlexpr-test-cos-acos-cosh-acosh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-div-libpd ctlexpr-test-div-pdlang: golden/libpd/ctlexpr-test-div.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-eq-neq-libpd ctlexpr-test-eq-neq-pdlang: golden/libpd/ctlexpr-test-eq-neq.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-erf-erfc-libpd ctlexpr-test-erf-erfc-pdlang: golden/libpd/ctlexpr-test-erf-erfc.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-exc-or-libpd ctlexpr-test-exc-or-pdlang: golden/libpd/ctlexpr-test-exc-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-exp-libpd ctlexpr-test-exp-pdlang: golden/libpd/ctlexpr-test-exp.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-expm1-libpd ctlexpr-test-expm1-pdlang: golden/libpd/ctlexpr-test-expm1.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-fact-libpd ctlexpr-test-fact-pdlang: golden/libpd/ctlexpr-test-fact.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-finite-libpd ctlexpr-test-finite-pdlang: golden/libpd/ctlexpr-test-finite.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-float-libpd ctlexpr-test-float-pdlang: golden/libpd/ctlexpr-test-float.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-if-libpd ctlexpr-test-if-pdlang: golden/libpd/ctlexpr-test-if.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-if2-libpd ctlexpr-test-if2-pdlang: golden/libpd/ctlexpr-test-if2.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-imodf-libpd ctlexpr-test-imodf-pdlang: golden/libpd/ctlexpr-test-imodf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-int-libpd ctlexpr-test-int-pdlang: golden/libpd/ctlexpr-test-int.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-isinf-libpd ctlexpr-test-isinf-pdlang: golden/libpd/ctlexpr-test-isinf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-isnan-libpd ctlexpr-test-isnan-pdlang: golden/libpd/ctlexpr-test-isnan.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ldexp-libpd ctlexpr-test-ldexp-pdlang: golden/libpd/ctlexpr-test-ldexp.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ln-log-libpd ctlexpr-test-ln-log-pdlang: golden/libpd/ctlexpr-test-ln-log.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log10-libpd ctlexpr-test-log10-pdlang: golden/libpd/ctlexpr-test-log10.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log1p-libpd ctlexpr-test-log1p-pdlang: golden/libpd/ctlexpr-test-log1p.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log-and-libpd ctlexpr-test-log-and-pdlang: golden/libpd/ctlexpr-test-log-and.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log-or-libpd ctlexpr-test-log-or-pdlang: golden/libpd/ctlexpr-test-log-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-lte-gte-libpd ctlexpr-test-lte-gte-pdlang: golden/libpd/ctlexpr-test-lte-gte.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-lt-gt-libpd ctlexpr-test-lt-gt-pdlang: golden/libpd/ctlexpr-test-lt-gt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-min-max-libpd ctlexpr-test-min-max-pdlang: golden/libpd/ctlexpr-test-min-max.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-modf-libpd ctlexpr-test-modf-pdlang: golden/libpd/ctlexpr-test-modf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-modulo-libpd ctlexpr-test-modulo-pdlang: golden/libpd/ctlexpr-test-modulo.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-mult-libpd ctlexpr-test-mult-pdlang: golden/libpd/ctlexpr-test-mult.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-multi-line-libpd ctlexpr-test-multi-line-pdlang: golden/libpd/ctlexpr-test-multi-line.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-pow-libpd ctlexpr-test-pow-pdlang: golden/libpd/ctlexpr-test-pow.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-remainder-fmod-libpd ctlexpr-test-remainder-fmod-pdlang: golden/libpd/ctlexpr-test-remainder-fmod.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-rint-libpd ctlexpr-test-rint-pdlang: golden/libpd/ctlexpr-test-rint.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-shift-libpd ctlexpr-test-shift-pdlang: golden/libpd/ctlexpr-test-shift.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-sin-asin-sinh-asinh-libpd ctlexpr-test-sin-asin-sinh-asinh-pdlang: golden/libpd/ctlexpr-test-sin-asin-sinh-asinh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-skip-var-libpd ctlexpr-test-skip-var-pdlang: golden/libpd/ctlexpr-test-skip-var.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-sqrt-libpd ctlexpr-test-sqrt-pdlang: golden/libpd/ctlexpr-test-sqrt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-tan-atan-tanh-atanh-libpd ctlexpr-test-tan-atan-tanh-atanh-pdlang: golden/libpd/ctlexpr-test-tan-atan-tanh-atanh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-tilde-libpd ctlexpr-test-tilde-pdlang: golden/libpd/ctlexpr-test-tilde.out
	exact $@ $^
	trace $@ $^

# Pd's own rules: literal typing, integer division, bit operators, logic, functions, NaN, 64-bit ints, pow, the
# outlets' order, doubles, division by zero, fact. Each p139<x> fires on loadbang (the static fold); its p139q<x>
# twin fires after a [del 1] (the run-time queue).
p139a_lit-libpd p139a_lit-pdlang: golden/libpd/p139a_lit.out
	exact $@ $^
	trace $@ $^

p139b_div-libpd p139b_div-pdlang: golden/libpd/p139b_div.out
	exact $@ $^
	trace $@ $^

p139c_bits-libpd p139c_bits-pdlang: golden/libpd/p139c_bits.out
	exact $@ $^
	trace $@ $^

p139d_logic-libpd p139d_logic-pdlang: golden/libpd/p139d_logic.out
	exact $@ $^
	trace $@ $^

p139e_fn-libpd p139e_fn-pdlang: golden/libpd/p139e_fn.out
	exact $@ $^
	trace $@ $^

p139f_nan-libpd p139f_nan-pdlang: golden/libpd/p139f_nan.out
	exact $@ $^
	trace $@ $^

p139g_long-libpd p139g_long-pdlang: golden/libpd/p139g_long.out
	exact $@ $^
	trace $@ $^

p139h_pow-libpd p139h_pow-pdlang: golden/libpd/p139h_pow.out
	exact $@ $^
	trace $@ $^

p139i_order-libpd p139i_order-pdlang: golden/libpd/p139i_order.out
	exact $@ $^
	trace $@ $^

p139j_dbl-libpd p139j_dbl-pdlang: golden/libpd/p139j_dbl.out
	exact $@ $^
	trace $@ $^

p139k_dz-libpd p139k_dz-pdlang: golden/libpd/p139k_dz.out
	exact $@ $^
	trace-except $@ $^ "^expr divide by zero detected"

p139l_nan2-libpd p139l_nan2-pdlang: golden/libpd/p139l_nan2.out
	exact $@ $^
	trace $@ $^

p139m_fact-libpd p139m_fact-pdlang: golden/libpd/p139m_fact.out
	exact $@ $^
	trace $@ $^

p139qa_lit-libpd p139qa_lit-pdlang: golden/libpd/p139qa_lit.out
	exact $@ $^
	trace $@ $^

p139qb_div-libpd p139qb_div-pdlang: golden/libpd/p139qb_div.out
	exact $@ $^
	trace $@ $^

p139qc_bits-libpd p139qc_bits-pdlang: golden/libpd/p139qc_bits.out
	exact $@ $^
	trace $@ $^

p139qd_logic-libpd p139qd_logic-pdlang: golden/libpd/p139qd_logic.out
	exact $@ $^
	trace $@ $^

p139qe_fn-libpd p139qe_fn-pdlang: golden/libpd/p139qe_fn.out
	exact $@ $^
	trace $@ $^

p139qf_nan-libpd p139qf_nan-pdlang: golden/libpd/p139qf_nan.out
	exact $@ $^
	trace $@ $^

p139qg_long-libpd p139qg_long-pdlang: golden/libpd/p139qg_long.out
	exact $@ $^
	trace $@ $^

p139qh_pow-libpd p139qh_pow-pdlang: golden/libpd/p139qh_pow.out
	exact $@ $^
	trace $@ $^

p139qi_order-libpd p139qi_order-pdlang: golden/libpd/p139qi_order.out
	exact $@ $^
	trace $@ $^

p139qj_dbl-libpd p139qj_dbl-pdlang: golden/libpd/p139qj_dbl.out
	exact $@ $^
	trace $@ $^

p139qk_dz-libpd p139qk_dz-pdlang: golden/libpd/p139qk_dz.out
	exact $@ $^
	trace-except $@ $^ "^expr divide by zero detected"

p139ql_nan2-libpd p139ql_nan2-pdlang: golden/libpd/p139ql_nan2.out
	exact $@ $^
	trace $@ $^

p139qm_fact-libpd p139qm_fact-pdlang: golden/libpd/p139qm_fact.out
	exact $@ $^
	trace $@ $^

# hvcc mode vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md): hvcc's control expr
# semantics (C typing, an outlet order of its own), every row line-exact, and each also on wasm32 and thumbv7em
# (the derived rows). The golden is hvcc's HV_SIMD_NONE build by gcc only (no other SIMD flavour, no clang build). hvcc's tests/test_control_expr.py vectors (every patch of hvcc's tests/pd/control_expr but
# complex-expr2, which hvcc's own test leaves out) first.
ctlexpr-test-abs-hvcc: golden/hvcc/ctlexpr-test-abs.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-add-sub-hvcc: golden/hvcc/ctlexpr-test-add-sub.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-atan2-hvcc: golden/hvcc/ctlexpr-test-atan2.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-bit-and-hvcc: golden/hvcc/ctlexpr-test-bit-and.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-bit-or-hvcc: golden/hvcc/ctlexpr-test-bit-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-cbrt-hvcc: golden/hvcc/ctlexpr-test-cbrt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ceil-floor-hvcc: golden/hvcc/ctlexpr-test-ceil-floor.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-complex-expr1-hvcc: golden/hvcc/ctlexpr-test-complex-expr1.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-copysign-hvcc: golden/hvcc/ctlexpr-test-copysign.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-cos-acos-cosh-acosh-hvcc: golden/hvcc/ctlexpr-test-cos-acos-cosh-acosh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-div-hvcc: golden/hvcc/ctlexpr-test-div.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-eq-neq-hvcc: golden/hvcc/ctlexpr-test-eq-neq.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-erf-erfc-hvcc: golden/hvcc/ctlexpr-test-erf-erfc.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-exc-or-hvcc: golden/hvcc/ctlexpr-test-exc-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-expm1-hvcc: golden/hvcc/ctlexpr-test-expm1.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-exp-hvcc: golden/hvcc/ctlexpr-test-exp.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-fact-hvcc: golden/hvcc/ctlexpr-test-fact.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-finite-hvcc: golden/hvcc/ctlexpr-test-finite.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-float-hvcc: golden/hvcc/ctlexpr-test-float.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-if2-hvcc: golden/hvcc/ctlexpr-test-if2.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-if-hvcc: golden/hvcc/ctlexpr-test-if.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-imodf-hvcc: golden/hvcc/ctlexpr-test-imodf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-int-hvcc: golden/hvcc/ctlexpr-test-int.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-isinf-hvcc: golden/hvcc/ctlexpr-test-isinf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-isnan-hvcc: golden/hvcc/ctlexpr-test-isnan.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ldexp-hvcc: golden/hvcc/ctlexpr-test-ldexp.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-ln-log-hvcc: golden/hvcc/ctlexpr-test-ln-log.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log10-hvcc: golden/hvcc/ctlexpr-test-log10.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log1p-hvcc: golden/hvcc/ctlexpr-test-log1p.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log-and-hvcc: golden/hvcc/ctlexpr-test-log-and.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-log-or-hvcc: golden/hvcc/ctlexpr-test-log-or.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-lte-gte-hvcc: golden/hvcc/ctlexpr-test-lte-gte.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-lt-gt-hvcc: golden/hvcc/ctlexpr-test-lt-gt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-min-max-hvcc: golden/hvcc/ctlexpr-test-min-max.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-modf-hvcc: golden/hvcc/ctlexpr-test-modf.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-modulo-hvcc: golden/hvcc/ctlexpr-test-modulo.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-multi-line-hvcc: golden/hvcc/ctlexpr-test-multi-line.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-mult-hvcc: golden/hvcc/ctlexpr-test-mult.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-pow-hvcc: golden/hvcc/ctlexpr-test-pow.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-remainder-fmod-hvcc: golden/hvcc/ctlexpr-test-remainder-fmod.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-rint-hvcc: golden/hvcc/ctlexpr-test-rint.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-shift-hvcc: golden/hvcc/ctlexpr-test-shift.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-sin-asin-sinh-asinh-hvcc: golden/hvcc/ctlexpr-test-sin-asin-sinh-asinh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-skip-var-hvcc: golden/hvcc/ctlexpr-test-skip-var.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-sqrt-hvcc: golden/hvcc/ctlexpr-test-sqrt.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-tan-atan-tanh-atanh-hvcc: golden/hvcc/ctlexpr-test-tan-atan-tanh-atanh.out
	exact $@ $^
	trace $@ $^

ctlexpr-test-tilde-hvcc: golden/hvcc/ctlexpr-test-tilde.out
	exact $@ $^
	trace $@ $^

# p136: hvcc mode's own probes on the static loadbang schedule. p136a: a bang into the hot inlet after floats into
# the cold ones (each cold inlet stores, only the hot one fires).
p136a_cold_hot_order-hvcc: golden/hvcc/p136a_cold_hot_order.out
	exact $@ $^
	trace $@ $^

# p136b: a list into inlet 0 spreads over the inlets, then a float and a bang.
p136b_list_into_inlet0-hvcc: golden/hvcc/p136b_list_into_inlet0.out
	exact $@ $^
	trace $@ $^

# p136c: C typing: `$i1/2` an integer division, a float sum past 2^24 in binary32, `-$i1%3`; the five outlets fire
# in hvcc's order.
p136c_int_double_typing-hvcc: golden/hvcc/p136c_int_double_typing.out
	exact $@ $^
	trace $@ $^

# p136d: NaN from sqrt(-2) through isnan / `!=` / `<`, and `&&` / `||` / `if` short-circuit around a division by
# zero.
p136d_nan_short_circuit-hvcc: golden/hvcc/p136d_nan_short_circuit.out
	exact $@ $^
	trace $@ $^

# n136: the negative row, five outlets whose values are the same in Pd's and hvcc's semantics (7 + 1 ... 7 + 5):
# hvcc mode must not give Pd's outlet order (right to left, outlet k the k-th expression), so its trace differs from
# libpd's golden (`trace-differs`) as it equals hvcc's (`trace`).
n136_pd_outlet_order-hvcc: golden/hvcc/n136_pd_outlet_order.out
	exact $@ $^
	trace $@ $^
	trace-differs $@ $^ golden/libpd/n136_pd_outlet_order.out

# p138: an expr on the run-time control queue. p138a: driven by a `metro` that a `sel` stops.
p138a_metro-hvcc: golden/hvcc/p138a_metro.out
	exact $@ $^
	trace $@ $^

# p138b: floats into both inlets after a `del 4`.
p138b_del-hvcc: golden/hvcc/p138b_del.out
	exact $@ $^
	trace $@ $^

# p138c: a float through a send / receive bus.
p138c_bus-hvcc: golden/hvcc/p138c_bus.out
	exact $@ $^
	trace $@ $^

# p138d: every inlet kind ($f, $i) after a `del 1`: a list into inlet 0, a bang, floats into the cold inlets.
p138d_inlets-hvcc: golden/hvcc/p138d_inlets.out
	exact $@ $^
	trace $@ $^

# p138e: a box of three expressions after a `del 2`.
p138e_multi-hvcc: golden/hvcc/p138e_multi.out
	exact $@ $^
	trace $@ $^

# p138f: `if`, `&&`, `||` and `!` on a `metro`-driven count.
p138f_logic-hvcc: golden/hvcc/p138f_logic.out
	exact $@ $^
	trace $@ $^

# p138g: C typing on the queue: integer division, int / float conversions.
p138g_typing-hvcc: golden/hvcc/p138g_typing.out
	exact $@ $^
	trace $@ $^

# p138h: an outlet fed back into a cold inlet.
p138h_feedback-hvcc: golden/hvcc/p138h_feedback.out
	exact $@ $^
	trace $@ $^
