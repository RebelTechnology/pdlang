# `fudiformat` and `fudiparse` on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "fudiformat / fudiparse"): Pd's `fudiformat` has only an anything method, which
# outputs the bytes of the message's FUDI text (the selector, the atoms and, unless created `-u`, a `;` and a newline:
# `fudiformat_any`, src/x_misc.c at f009fd8d, `binbuf_gettext`, src/m_binbuf.c) as a list of floats, each a C `char`;
# `fudiparse` only a list method, which reads the floats as bytes (`binbuf_text`) and outputs each `;` / `,`-separated
# message, posting "got dollar sign in message" for one that holds a dollar. Each patch runs from its loadbang alone
# and drives a `dac~`; each row checks the audio and the trace (Pd's posts included) in libpd and pdlang mode vs libpd.
# What the static schedule does not model, and the run-time queue, are refused by name. hvcc mode refuses both
# (hvcc rejects the classes): vanilla.mk's `pvan_fudiformat*` / `pvan_fudiparse*` rows.

# Eight messages into `fudiformat` (a float-led list, a bang, a float, `symbol bar`, `foo 1 bar`, the empty list,
# `list foo`, `0.5 1e+20 -0`) and three of them into a `fudiformat -u`; each output printed.
fdi_a_fmt-libpd fdi_a_fmt-pdlang: golden/libpd/fdi_a_fmt.out
	exact $@ $^
	trace $@ $^

# Eleven byte lists into `fudiparse`: `a 1;b 2,c` (three messages), `1 2 3`, `7`, `list 4`, `symbol x`, `float 3`,
# `a\,b a\ b \$1` (backslashes quoting a comma, a space and a dollar), `1e+20 .5 -0 +5 1.5.3` (Pd's float grammar),
# a bang (no bytes), `;;,` (empty messages) and the UTF-8 bytes of `é 1`; each message printed (`print` quotes the
# atoms after the first) and back through a `fudiformat -u`.
fdi_b_parse-libpd fdi_b_parse-pdlang: golden/libpd/fdi_b_parse.out
	exact $@ $^
	trace $@ $^

# `fudiparse` of `a $1;b 2` (Pd's dollar post, then `b 2`), of `$x x$1` (a `$` before a digit inside an atom: the
# post) and the message `foo 1` (Pd's "fudiparse: no method for 'foo'" post).
fdi_c_post-libpd fdi_c_post-pdlang: golden/libpd/fdi_c_post.out
	exact $@ $^
	trace $@ $^

# Refused: `fudiformat -x` (vanilla Pd posts "fudiformat: unsupported mode '-x'" at load).
fdi_d_mode-libpd fdi_d_mode-pdlang:
	refused $@ $^ '`fudiformat` (object 2): a mode other than `-u` or `-t` (vanilla Pd posts "fudiformat: unsupported mode '"'"'-x'"'"'" at load) is not modelled'

# Refused: the byte 300 into `fudiparse` (a C `char` conversion with no defined value).
fdi_e_byte-libpd fdi_e_byte-pdlang:
	refused $@ $^ '`fudiparse` (object 2): a byte of 300 (only -128 to 255 have a defined C `char` conversion) is not modelled'

# Refused: `fudiformat` and `fudiparse` fed by a `metro`, on the run-time queue.
fdi_f_queue-libpd fdi_f_queue-pdlang:
	refused $@ $^ '`fudiformat` (object 3): `fudiformat` / `fudiparse` on the run-time queue (a list whose length is the length of a run-time message'"'"'s text, or the messages read from a run-time list of bytes) is not modelled; only the static loadbang schedule lowers them'
