# A loadbang-time float into a filter's coefficient inlet on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md "Scope rule"): `lop~`'s cutoff (inlet 1, a signal inlet with a scalar: a
# message-driven `sig~` holding the creation cutoff), `hip~`'s cutoff (inlet 1), `bp~`'s centre and q (inlets 1, 2)
# and `vcf~`'s q (inlet 2), each kept in its carrier (`desugar::pd_sigmeth_inlets`). `dev route` prints `route:
# static` for the fst_a .. fst_h patches and `route: queue` for the fst_r ones, whose float comes from a `metro`.
# Each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# One loadbang float into `lop~` 1, `vcf~` 2, `hip~` 1 and `bp~` 1.
fst_a_lop-libpd fst_a_lop-pdlang: golden/libpd/fst_a_lop.out
	exact $@ $^
	trace $@ $^

fst_b_vcfq-libpd fst_b_vcfq-pdlang: golden/libpd/fst_b_vcfq.out
	exact $@ $^
	trace $@ $^

fst_c_hip-libpd fst_c_hip-pdlang: golden/libpd/fst_c_hip.out
	exact $@ $^
	trace $@ $^

fst_d_bpfc-libpd fst_d_bpfc-pdlang: golden/libpd/fst_d_bpfc.out
	exact $@ $^
	trace $@ $^

# A `value` on the way: a loadbang float stored into a name, a bang of another box of the name into `lop~` 1 / `vcf~` 2.
fst_e_vlop-libpd fst_e_vlop-pdlang: golden/libpd/fst_e_vlop.out
	exact $@ $^
	trace $@ $^

fst_f_vvcf-libpd fst_f_vvcf-pdlang: golden/libpd/fst_f_vvcf.out
	exact $@ $^
	trace $@ $^

# `bp~`'s q inlet 2.
fst_g_bpq-libpd fst_g_bpq-pdlang: golden/libpd/fst_g_bpq.out
	exact $@ $^
	trace $@ $^

# Two loadbang floats into each inlet (`lop~` / `hip~` / `bp~` 1, `vcf~` / `bp~` 2): the later one wins.
fst_h_two-libpd fst_h_two-pdlang: golden/libpd/fst_h_two.out
	exact $@ $^
	trace $@ $^

# A `vcf~` whose q its carrier holds also lowers its `clear` (a `[clear(` 300 ms after load, folded by the static
# schedule's `delay` dispatch).
fst_i_vclear-libpd fst_i_vclear-pdlang: golden/libpd/fst_i_vclear.out
	exact $@ $^
	trace $@ $^

# A run-time source (a `metro` counter) into each inlet kind keeps the run-time queue: `lop~`'s signal-scalar cutoff,
# the `hip~` / `bp~` float inlets (`bp~`'s centre and q), `vcf~`'s q.
fst_r_lop-libpd fst_r_lop-pdlang: golden/libpd/fst_r_lop.out
	exact $@ $^
	trace $@ $^

fst_r_hipbp-libpd fst_r_hipbp-pdlang: golden/libpd/fst_r_hipbp.out
	exact $@ $^
	trace $@ $^

fst_r_vcf-libpd fst_r_vcf-pdlang: golden/libpd/fst_r_vcf.out
	exact $@ $^
	trace $@ $^
