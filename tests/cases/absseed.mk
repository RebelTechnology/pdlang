# The default seeds of `random` and `noise~` boxes inside abstractions and sub-patches (docs/CLI.md `--noise-seed`,
# `--random-seed`): the k-th box in file order, the contents of an abstraction or a sub-patch where it appears, takes
# the state Pd's k-th object starts at, in every mode. hvcc's goldens carry the same seeds in hvcc's constructor order
# (tests/oracle/hvcc_gen.py).

# A `noise~` in an abstraction (`p393n_abs`) placed before the root's own `noise~`, one per channel.
p393a_noise-hvcc: golden/hvcc/p393a_noise.out
	exact $@ $^
	trace $@ $^

p393a_noise-libpd p393a_noise-pdlang: golden/libpd/p393a_noise.out
	exact $@ $^
	trace $@ $^

# `random \$1` in two instances of `p393r_abs` (ranges 10 and 7), a root `random 100` between them, each printed.
p393b_random-hvcc: golden/hvcc/p393b_random.out
	exact $@ $^
	trace $@ $^

p393b_random-libpd p393b_random-pdlang: golden/libpd/p393b_random.out
	exact $@ $^
	trace $@ $^

# As p393a_noise, with an inline sub-patch in the abstraction's place.
p393c_noisesub-hvcc: golden/hvcc/p393c_noisesub.out
	exact $@ $^
	trace $@ $^

p393c_noisesub-libpd p393c_noisesub-pdlang: golden/libpd/p393c_noisesub.out
	exact $@ $^
	trace $@ $^

# Four `random` of one range: a root one, one in a sub-patch of the abstraction `p393m_abs`, the abstraction's own
# after it, and a second root one.
p393d_nested-hvcc: golden/hvcc/p393d_nested.out
	exact $@ $^
	trace $@ $^

p393d_nested-libpd p393d_nested-pdlang: golden/libpd/p393d_nested.out
	exact $@ $^
	trace $@ $^

# The same four with a range each, which hvcc_gen.py checks against hvcc's C: the order of p393d_nested is hvcc's.
p393e_ranges-hvcc: golden/hvcc/p393e_ranges.out
	exact $@ $^
	trace $@ $^

p393e_ranges-libpd p393e_ranges-pdlang: golden/libpd/p393e_ranges.out
	exact $@ $^
	trace $@ $^
