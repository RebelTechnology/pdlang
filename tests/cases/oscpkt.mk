# `oscformat` and `oscparse` on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "oscformat / oscparse"): Pd's `oscformat` writes a list as the bytes of an OSC
# message (its address, a `,`-led type string, the 4-byte-aligned data: `oscformat_list`, src/x_misc.c at
# f009fd8d) and takes `set` (the address) and `format` (the type string); `oscparse` reads a list of bytes (a
# `#bundle` element by element) and sends the address part count on its right outlet, then the address parts and
# the values as a list on its left (`oscparse_list`); a malformed packet is Pd's post. Each patch runs from its
# loadbang alone and drives a `dac~`; each row checks the audio and the trace (Pd's posts included) in libpd and
# pdlang mode vs libpd. What the static schedule does not model, and the run-time queue, are refused by name. hvcc
# mode refuses both (hvcc rejects the classes): vanilla.mk's `pvan_oscformat*` / `pvan_oscparse*` rows.

# Six `oscformat` boxes: an address of symbols fed a float-led list, a float, a bang, `symbol bar`, `list foo 1`,
# `set /c 1 d` then a float, `format i` then a float, the empty list, an empty `set`, an empty `format`; `-f fisb`
# (a float, a truncated int, a symbol, a blob with a size, then a symbol with no type letter left) and a float where
# `s` is asked (Pd's post); `-f b` with a symbol, a negative and a too-large size, and the atoms after a blob; an
# address with a leading `/` and a float (`-0 0.1 1e+20 -3e+38` as `f`); `[oscformat -f]` (an address `/-f`); and
# `format` with a bad letter twice, a selector it has no method for and a float (Pd's posts, then the packet).
osp_a_fmt-libpd osp_a_fmt-pdlang: golden/libpd/osp_a_fmt.out
	exact $@ $^
	trace $@ $^

# `oscparse` of `oscformat`'s packets (the `-f fisb` one, and with `-n` an address read by `strtod`: `1`, `2.5x`,
# `0.5`, `1e`, `0abc` and `+3` floats, `foo`, `-` and `e5` symbols), and of hand-written bytes: an `,is` message, a
# `#bundle` of two messages, a blob, four `f` values (`-0`, a denormal and an infinity sent as 0, `1e+20`), an
# unknown tag (Pd's post, then the message) and an address with a doubled `/`.
osp_b_parse-libpd osp_b_parse-pdlang: golden/libpd/osp_b_parse.out
	exact $@ $^
	trace $@ $^

# Pd's `oscparse` posts: a symbol in the list, a malformed bundle, a bad bundle element size, no leading slash, a
# malformed type string (no `,`; a `,` last), a message that ends early, the message `foo 1` (no method) and
# `symbol x`; a bang sends nothing.
osp_c_post-libpd osp_c_post-pdlang: golden/libpd/osp_c_post.out
	exact $@ $^
	trace $@ $^

# Refused: `oscformat` and `oscparse` fed by a `metro`, on the run-time queue.
osp_d_queue-libpd osp_d_queue-pdlang:
	refused $@ $^ '`oscformat` (object 3): `oscformat` / `oscparse` on the run-time queue (a list whose length is the length of an OSC packet built from a run-time message, or the message read from a run-time list of bytes) is not modelled; only the static loadbang schedule lowers them'

# Refused: `oscformat -f fq` (vanilla Pd posts its bad-letter error at load).
osp_e_type-libpd osp_e_type-pdlang:
	refused $@ $^ '`oscformat` (object 2): a creation type string with a letter other than f, i, s or b (vanilla Pd posts "oscformat '"'"'q'"'"' may only contain '"'"'f'"'"', '"'"'i'"'"'. '"'"'s'"'"', and/or '"'"'b'"'"'" at load) is not modelled'

# Refused: `oscparse` of `47 97`, whose type string would lie past the list (vanilla Pd reads past it).
osp_f_end-libpd osp_f_end-pdlang:
	refused $@ $^ '`oscparse` (object 2): a message whose type string lies past its end (vanilla Pd reads past its list) is not modelled'
