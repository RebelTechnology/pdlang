# A fed filter or `clip~` with a symbol creation argument in hvcc mode: `osc~ 440` into the box, into `*~ 0.1`, into
# `dac~`. hvcc's abstraction of the class (libs/pd/<class>.pd) passes the symbol to a `[f $N]` / `__var $N` (or a
# `min~` / `max~`), and hvcc builds it: the first float binop of the loadbang chain behind it drops the symbol, so the
# coefficient cells that chain sets keep their init values (`lop~ foo`, `hip~ foo`, `bp~ 1 foo`: silent; `bp~ foo`,
# `biquad~ foo`: the input unchanged; `biquad~ 1 foo`: a1 -1, a2 0), and a symbol `clip~` bound is the zero buffer
# (`clip~ foo`: lower 0; `clip~ 1 foo`: upper 0). Each row is exact vs hvcc's own render. The unconnected boxes are
# tests/cases/hvsymarg.mk's; Pd does not create these boxes, and the libpd / pdlang modes refuse them
# (tests/cases/fbat.mk's `-libpd` / `-pdlang` rows).

hvfd_lop-hvcc: golden/hvcc/hvfd_lop.out
	exact $@ $^
	trace $@ $^

hvfd_hip-hvcc: golden/hvcc/hvfd_hip.out
	exact $@ $^
	trace $@ $^

hvfd_bp-hvcc: golden/hvcc/hvfd_bp.out
	exact $@ $^
	trace $@ $^

hvfd_bp2-hvcc: golden/hvcc/hvfd_bp2.out
	exact $@ $^
	trace $@ $^

hvfd_biquad-hvcc: golden/hvcc/hvfd_biquad.out
	exact $@ $^
	trace $@ $^

hvfd_biquad2-hvcc: golden/hvcc/hvfd_biquad2.out
	exact $@ $^
	trace $@ $^

hvfd_clip-hvcc: golden/hvcc/hvfd_clip.out
	exact $@ $^
	trace $@ $^

hvfd_clip2-hvcc: golden/hvcc/hvfd_clip2.out
	exact $@ $^
	trace $@ $^
