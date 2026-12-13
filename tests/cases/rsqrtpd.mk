# `rsqrt~` / `q8_rsqrt~` on a varying signal in libpd and pdlang mode: Pd's `sigrsqrt_perform` (src/d_math.c) computes
# `1./sqrt(f)` in double and rounds it once to float, which differs from the binary32 `1.0f / sqrtf(f)` in an ulp of
# about a quarter of the inputs. Each row checks the audio and the trace vs libpd.

# A `phasor~ 3` scaled to 0.01 .. 4.01 into `rsqrt~` (left) and `q8_rsqrt~` (right) at the root.
prsq_a_root-libpd prsq_a_root-pdlang: golden/libpd/prsq_a_root.out
	exact $@ $^
	trace $@ $^

# The same input into an `rsqrt~` in a `block~ 128` sub-patch (left) and in a plain sub-patch (right).
prsq_b_sub-libpd prsq_b_sub-pdlang: golden/libpd/prsq_b_sub.out
	exact $@ $^
	trace $@ $^
