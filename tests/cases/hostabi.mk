# Host messages with atoms (symbols, selectors, lists of floats and symbols) into plain receives: the `msg` events
# of tests/events.h, one host send's typed atoms (docs/DESIGN-host-abi.md section 2). In libpd and pdlang mode a
# leading symbol is the selector and the rows are judged against libpd's golden (oracle/libpd_render.c sends the
# atoms with libpd_symbol / libpd_finish_message / libpd_finish_list); in hvcc mode atom i is element i, no
# selector, judged against hvcc's golden (oracle/hvcc_render.c: hv_sendSymbolToReceiver, or an HvMessage of typed
# elements). Every patch's receive is `[r NAME @hv_param]`, so hvcc lists it and Pd ignores the attribute.
#
# The `#off` rows are written but not enabled: each line starts with `#off`, and removing that prefix enables the
# row. tests/host.c sends a `msg` event's typed atoms through pdlang_send, and a refused send fails the render (exit
# 3). Their goldens are made as any golden is once a row names them; a `#off` row names none, so `make golden` skips
# them. Why each is off (docs/DESIGN-host-abi.md section 9):
# - the pd-mode phab_print, phab_route, phab_unpack, phab_symbol, phab_selector: their patches do not name the
#   symbols their events send (`foo`, `bar`, ...), which pdlang_send refuses until the run-time symbol pool (S6);
#   the H3a / H3b rows below name theirs. phab_print also sends `list x 1` and a selector no `route` names.
# - phab_route-hvcc, phab_selector-hvcc, phab_h3late-hvcc, phab_unpack-hvcc, phab_symbol-hvcc: hvcc mode gives
#   typed-element arms (a symbol or a bang element) only to a receiver whose first-hop boxes are all `[print]`s
#   (code size, docs/OWL-PROFILING.md section 26 "H3b"); these receivers feed a `route`, a message box, `unpack` or
#   `[symbol]`, so pdlang_send answers 0 for their symbol messages.
#
# The `$0` rows (phab_dollar0, phab_dz_root) send floats only to a `$0` receive, named as pdlang expands it (the name
# a host finds in pdlang_param_info): the root canvas 1001, the k-th abstraction instance 1001 + k, as Pd counts
# them. oracle/libpd_render.c maps each such name to Pd's numbering, which starts at libpd's own root number. A bang
# into a plain `$0` receive is left out: pdlang_send gives a bang only to an `@hv_event` receiver (H3).
#
# What each golden's trace holds (each patch's audio is silence):
# - phab_print: `[r hab_in] -> [print hab]`, every shape: Pd prints `bang`, `3`, `symbol foo`, `foo` (a lone
#   selector), `1 2 3`, `1 x 2`, `set 3`, `list x 1` (a list led by a symbol keeps the word), `foo 1 bar`; hvcc the
#   same lines (its print joins the elements, a symbol element `symbol` or `list` printed as a word).
# - phab_route: `[route set foo]`: `set: 3`, `foo: 1 2`, `other: bar 4`, `other: 5`, `set: bang` (a bare `set`),
#   `foo: baz` in both.
# - phab_unpack: `[unpack s f]`: Pd's `s: symbol foo` / `f: 3` for `list foo 3`, and the selector unpacked as the
#   symbol for `bar 4`; hvcc has no selector, so `list foo 3` unpacks `list` / `foo`, and `bar 4` `bar` / `4`.
# - phab_symbol: `[symbol]` fed `symbol foo`, `bar` (Pd's pdsymbol_anything takes the selector), `symbol baz`, and
#   banged: Pd `symbol foo` twice, `symbol bar` twice, `symbol baz`; hvcc passes the first message whole (`symbol
#   foo`) and a bang outputs the symbol's hash (`0x6D60E6E`), as hvcc's [symbol] keeps one.
# - phab_list6: a 6-float list (two `msg`, one `list` event) printed whole and through `[unpack f f f f f f]`, the
#   same lines in both.
# - phab_selector: `set hello 2`, `set 7` and `add2 9` into a message box `[empty(`, each followed by a bang: Pd
#   `hello 2`, `7`, `7 9`; hvcc's message box takes no `set` / `add2` and prints `empty` for each message and bang.
# - phab_dollar0: two instances of phab_dz_abs, `[phab_dz_abs one]` and `[phab_dz_abs two]`, each `[r $0-x] ->
#   [print $1]`, addressed as `1002-x` and `1003-x`: `one: 1`, `two: 2`, `two: 3`. Pd only (hvcc lists no `$0`
#   receive).
# - phab_dz_root: a root `[r $0-y] -> [print root]` beside `[phab_dz_abs one]`, addressed as `1001-y` and `1002-x`:
#   `root: 1`, `one: 2`, `root: 3`. Pd only.
# - phab_hvbang: hvcc only (libpd_render refuses a bang among other atoms): `1 bang 2`, `bang x`, and delayed msg
#   events (`+0.5`, `+1`), stamped 0.5 / 1 ms after their block. An unconnected `[x late foo(` names its symbols (hvcc
#   mode's symbol table is the message boxes' symbols); phab_print's `[symbol foo x set list bar(` likewise.

# Every shape of message, printed.
#offphab_print-libpd phab_print-pdlang: golden/libpd/phab_print.out
#off	exact $@ $^
#off	trace $@ $^

phab_print-hvcc: golden/hvcc/phab_print.out
	exact $@ $^
	trace $@ $^

# Selector messages into `[route set foo]`.
#offphab_route-libpd phab_route-pdlang: golden/libpd/phab_route.out
#off	exact $@ $^
#off	trace $@ $^

#offphab_route-hvcc: golden/hvcc/phab_route.out
#off	exact $@ $^
#off	trace $@ $^

# A list led by a symbol and selector messages into `[unpack s f]`.
#offphab_unpack-libpd phab_unpack-pdlang: golden/libpd/phab_unpack.out
#off	exact $@ $^
#off	trace $@ $^

#offphab_unpack-hvcc: golden/hvcc/phab_unpack.out
#off	exact $@ $^
#off	trace $@ $^

# A symbol into `[symbol]`, then a bang.
#offphab_symbol-libpd phab_symbol-pdlang: golden/libpd/phab_symbol.out
#off	exact $@ $^
#off	trace $@ $^

#offphab_symbol-hvcc: golden/hvcc/phab_symbol.out
#off	exact $@ $^
#off	trace $@ $^

# 6-float lists, past the default 4 atoms, at `--max-host-atoms=8` (HOST_MAX_ATOMS) in every mode.
HOST_MAX_ATOMS.phab_list6 := 8
phab_list6-libpd phab_list6-pdlang: golden/libpd/phab_list6.out
	exact $@ $^
	trace $@ $^

phab_list6-hvcc: golden/hvcc/phab_list6.out
	exact $@ $^
	trace $@ $^

# The same patch at the default 4 atoms: its 6-atom `msg` and `list` events are `!` events (pdlang_send answers 0;
# the oracles send nothing for them), its 4-, 2- and 3-float ones pass. Each golden is the prints of `1 2 3 4`,
# `5 6` and `11 12 13`, whole (`all: ...`) and through `[unpack f f f f f f]` (its outlets right to left).
phab_list6d-libpd phab_list6d-pdlang: golden/libpd/phab_list6d.out
	exact $@ $^
	trace $@ $^

phab_list6d-hvcc: golden/hvcc/phab_list6d.out
	exact $@ $^
	trace $@ $^

# `set` / `add2` into a message box, each followed by a bang.
#offphab_selector-libpd phab_selector-pdlang: golden/libpd/phab_selector.out
#off	exact $@ $^
#off	trace $@ $^

#offphab_selector-hvcc: golden/hvcc/phab_selector.out
#off	exact $@ $^
#off	trace $@ $^

# A `$0` receive in two instances of one abstraction, each addressed by its expanded name.
phab_dollar0-libpd phab_dollar0-pdlang: golden/libpd/phab_dollar0.out
	exact $@ $^
	trace $@ $^

# A root `$0` receive beside an abstraction instance's.
phab_dz_root-libpd phab_dz_root-pdlang: golden/libpd/phab_dz_root.out
	exact $@ $^
	trace $@ $^

# The pd modes' host bang, `symbol S` and selector messages at --host-atoms=all, the default
# (docs/DESIGN-host-abi.md section 2): each patch names
# the symbols its accepted events send, so they are in the plan's symbol table, and a `!` event is one pdlang_send
# answers 0 (the oracle sends nothing for it).
# - phab_h3bang: a bang into a plain `@hv_param` receive feeding `[print b]` and `[f 7] -> [print f]`: `b: bang`,
#   `f: 7`, then a float, a bang and a list (`[f]` takes the list's first atom).
# - phab_h3sym: `symbol foo` into `[symbol]` and `[print p]` (the loadbang's `[symbol foo(` into the `[symbol]`'s
#   right inlet makes `foo` known); refused: `symbol nope` (no id), `symbol foo` into a receive whose `[+ 1]` has no
#   symbol arm.
# - phab_h3route: `set`, `set 3`, `foo 1 2`, `foo 1 2 3` into `[route set foo]`, a float and `symbol set` (the
#   selector `symbol` is no case) into its reject outlet; refused: `bar 4` (no id).
# - phab_h3notab: a plan with no symbol table (`[+ 1]` only): every symbol atom refused, the floats printed.
phab_h3bang-libpd phab_h3bang-pdlang: golden/libpd/phab_h3bang.out
	exact $@ $^
	trace $@ $^

phab_h3sym-libpd phab_h3sym-pdlang: golden/libpd/phab_h3sym.out
	exact $@ $^
	trace $@ $^

phab_h3route-libpd phab_h3route-pdlang: golden/libpd/phab_h3route.out
	exact $@ $^
	trace $@ $^

phab_h3notab-libpd phab_h3notab-pdlang: golden/libpd/phab_h3notab.out
	exact $@ $^
	trace $@ $^

# A symbol after the first atom, in every mode (docs/DESIGN-host-abi.md section 2): `[r h3l @hv_param]` into
# `[print p]` and `[route foo] -> [print foo]`, `[print other]`; a second `[route x bar]` (no outlet connected) names
# `x` and `bar`, so each mode's plan has them in its symbol table. `1 x 2` and `3 bar` are lists (route's reject
# outlet), `foo 1 bar`, `foo x` and `foo 1 2` messages route's `foo` takes; hvcc's golden has the same lines (its row
# is off, above).
phab_h3late-libpd phab_h3late-pdlang: golden/libpd/phab_h3late.out
	exact $@ $^
	trace $@ $^

#offphab_h3late-hvcc: golden/hvcc/phab_h3late.out
#off	exact $@ $^
#off	trace $@ $^

# --host-atoms=float (HOST_ATOMS): a receiver takes 1-4 floats, and a bang only as an `@hv_event` receiver.
# - phab_h3float: `f: 1`, `f: 2 3`, `e: bang`, `f: 1 2 3 4`; refused: a bang and `symbol foo` into the `@hv_param`
#   receive `h3f`, and `symbol foo` and a bang into `h3s` (whose `[symbol]` takes both at the default, all; `foo` is
#   known from the loadbang's `[symbol foo(`).
HOST_ATOMS.phab_h3float := float
phab_h3float-libpd phab_h3float-pdlang: golden/libpd/phab_h3float.out
	exact $@ $^
	trace $@ $^

# hvcc's bang element inside a message, and delayed msg events.
phab_hvbang-hvcc: golden/hvcc/phab_hvbang.out
	exact $@ $^
	trace $@ $^

# pdlang_send by descriptor index, enabled: the rows' events are floats into `[r hab_in @hv_param] -> [print hab]`
# around events the host expects refused (tests/events.h `!<target>`: tests/host.c fails the render unless
# pdlang_send answers 0, and the oracles send nothing for them), so each golden is the floats' prints only:
# `hab: 1`, then the last float's. phab_range sends to indices out of range (the entry count 1, 99, -1, 1000000: a
# float, a bang, a list, a msg); phab_outidx to the index of the output entry `s hab_out @hv_param`, which the same
# receive feeds (a float, a bang, a list).
phab_range-libpd phab_range-pdlang: golden/libpd/phab_range.out
	exact $@ $^
	trace $@ $^

phab_range-hvcc: golden/hvcc/phab_range.out
	exact $@ $^
	trace $@ $^

phab_outidx-libpd phab_outidx-pdlang: golden/libpd/phab_outidx.out
	exact $@ $^
	trace $@ $^

phab_outidx-hvcc: golden/hvcc/phab_outidx.out
	exact $@ $^
	trace $@ $^

# MIDI output beside host parameters, vs hvcc's API: `notein -> noteout`, `[r foo @hv_param] -> [ctlout 7 2]`, the
# velocity into `[s Level @hv_param]` and `[r Gain @hv_param] -> [t b] -> [s Done @hv_event]`, with host sends and
# the descriptor checked (its golden's -sends and -info qualifiers). The notes go to `__hv_notein` by its hash (the
# type-4 entry with it); `!__hv_noteout` sends to the noteout's type-5 entry, which the host expects refused. hvcc's
# descriptor lists no MIDI output send (hvcc/compiler.py filter_midi_from_out_parameters; tests/oracle/hvcc_meta.py),
# pdlang's has them as type-5 entries, which the param-info check drops with the type-4 ones.
phab_midiout-hvcc: golden/hvcc-sends-info/phab_midiout.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# A full pending cap (HOST_PENDING, `--max-host-pending=4`) in every mode: `[r hpend @hv_param] -> [print p]` takes 4
# messages before a block (floats and a list) and refuses the 5th and 6th (`!` events, which the oracles do not send:
# hvcc's own input queue and Pd take every message); after the block the queue is free again, so 9 and 10 pass, then
# 11..14 fill it once more and 15 is refused. Each golden is the prints `p: 1`, `p: 2`, `p: 3 4`, `p: 5`, `p: 9`, ...,
# `p: 14`.
HOST_PENDING.phab_pend := 4
phab_pend-libpd phab_pend-pdlang: golden/libpd/phab_pend.out
	exact $@ $^
	trace $@ $^

phab_pend-hvcc: golden/hvcc/phab_pend.out
	exact $@ $^
	trace $@ $^

# `--host-send` (HOST_SEND): the plain `[s hout]` and the `;` part to `hout2` also go to the host, before the in-patch
# receive `[r hout] -> [print in]`; libpd's golden binds both names (oracle/libpd_hostsend.c --sends), so each message
# is a `send 0x<hash>:` trace line before its print: 1, the list 2 3, `hout2 4 5` (no receive in the patch), a bang
# through `[t b] -> [s hout]`, the list 5 6 7 8. Pd modes only: hvcc's oracle has no such hook (hvcc mode's call is a
# unit test, driver/tests.rs).
HOST_SEND.phab_hsend := hout,hout2
phab_hsend-libpd phab_hsend-pdlang: golden/libpd/phab_hsend.out
	exact $@ $^
	trace $@ $^

# `--host-send=x` and a send nothing feeds: `[osc~ 440] -> [dac~]` beside an unconnected `[s x]`, which never sends
# (no message enters it), so the build is the one without the flag (no hook, no run-time queue) and warns
# `unused-host-send`; the golden is the tone. phab_hsfed is the same with `[loadbang] -> [s x]`, a fed send the name
# uses: the host gets the load-time bang, `send 0x<hash>: bang` at 0, as libpd's golden traces it (the HOST_SEND
# patches' goldens are the host-send oracle's, oracle/libpd_hostsend.c, which binds the names while the patch loads
# too). Pd modes only, as phab_hsend (the driver unit test covers hvcc mode).
HOST_SEND.phab_hsunfed := x
phab_hsunfed-libpd phab_hsunfed-pdlang: golden/libpd/phab_hsunfed.out
	exact $@ $^

HOST_SEND.phab_hsfed := x
phab_hsfed-libpd phab_hsfed-pdlang: golden/libpd/phab_hsfed.out
	exact $@ $^
	trace $@ $^

# `--host-send=x` and a message box's `;` part: phab_hsmsgu is the tone beside an unconnected `[; x 1(`, which never
# sends (nothing enters it, and without -fhost-gui the host cannot click it), so the build is the one without the
# flag and warns `unused-host-send`; phab_hsmsgf is the same with `[loadbang] -> [; x 1(`, a fed `;` part the name
# uses: the host gets the load-time `send 0x<hash>: 1` at 0, as phab_hsfed's bang (bound at load, x is no name Pd
# finds unbound, so it posts no `x: no such object`). Pd modes only, as phab_hsend (the driver unit test covers
# hvcc mode, where `[; x 1(` is hvcc's local message `x 1`).
HOST_SEND.phab_hsmsgu := x
phab_hsmsgu-libpd phab_hsmsgu-pdlang: golden/libpd/phab_hsmsgu.out
	exact $@ $^

HOST_SEND.phab_hsmsgf := x
phab_hsmsgf-libpd phab_hsmsgf-pdlang: golden/libpd/phab_hsmsgf.out
	exact $@ $^
	trace $@ $^

# `--host-send=x -fhost-gui` and a box nothing feeds that the host clicks (`click 2` twice, phab_hsgui.gui): the tone
# beside `[0 \; x 1 \; x 2(` into `[print L]`, and `[r x] -> [print X]`. Each click runs the box as Pd's
# `message_click` does: `L: 0`, then each `;` part to `x` in order, a `send 0x<hash>:` trace line before its print
# (`1`, `2`), as libpd's GUI oracle binds x (oracle/libpd_gui.c --sends). Pd modes only, as phab_hsend.
HOST_SEND.phab_hsgui := x
HOST_GUI.phab_hsgui := 1
phab_hsgui-libpd phab_hsgui-pdlang: golden/libpd-gui/phab_hsgui.out
	exact $@ $^
	trace $@ $^
