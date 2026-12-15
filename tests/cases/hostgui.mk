# `-fhost-gui` (docs/DESIGN-host-gui.md): a patch's GUI and message boxes addressed by box index. Each patch has the
# HOST_GUI argument (tools/cases.py): render.sh builds it with -fhost-gui and links host.c's -fhost-gui build
# (host-gui.o), which performs the patch's `.gui` user actions (tests/gui_events.h: `gui <id> [<atom>...]` through
# pdlang_gui_input, `click <id>` through pdlang_box_click, `!<id>` expected refused) and writes each displayed value
# pdlang_host_gui reports as a trace line, `<ms>\tgui <id>: <atoms>`. The rows are judged against
# golden/libpd-gui/<patch>.out, the GUI oracle's render (oracle/libpd_gui.c: the same actions on the Pd objects by
# their index in the canvas's gl_list, each box's value read from its struct after every tick, a display line after
# each tick's console lines for each box whose value changed, every value box after the first tick).
#
# Every row is on (none is `#off`): they need the displayed value (docs/DESIGN-host-gui.md section 6), the user
# action of the float boxes and the msg click, the bng, the old dials and a tgl with its init flag, and
# the symbol and list boxes; phg_dead's rows check the `host-gui-box` warning. ELSE's `knob` has no row: the GUI oracle does not load ELSE, so its user action
# and value are judged by lower/abi/hostgui_tests.rs.
#
# What each golden's trace holds (docs/DESIGN-host-gui.md section 3; each patch's audio is silence):
# - phg_bng: a click bangs (`B: bang`, `gui 0: bang`); two clicks in one block print two bangs and one display line;
#   a float into the bng, a click event on it and the indices 1 and -1 are refused.
# - phg_tgl: a click flips 0 -> 1 -> 0, a float sets and outputs it (5, then 5 again: output, no echo; -2.5); the
#   second tgl (init 1, nonzero 3) outputs 3 at load, which the first block reports.
# - phg_hsl, phg_vsl: a float clipped to the slider's range (either order), then output; no atoms is refused.
# - phg_nbx: a float set and output, not clipped to 0..100 (250 holds).
# - phg_hradio, phg_vradio: a float selects a cell, truncated and clipped (2.7 -> 2, 9 -> 7); a float into the
#   hradio's inlet through [r rin] holds 2.7 and reports it.
# - phg_hdl, phg_vdl: the old dials: `<old> 0` / `<new> 1` pairs (vdl's single change: `<new> 1` only); the value
#   reported is the selected cell.
# - phg_atoms: the first block shows `gui 0: 0`, the symbolatom's empty symbol (`gui 2: `) and the listbox's no atoms
#   (`gui 4:`); then the floatatom (not clipped: -200000), the symbolatom (`Y: symbol hello`, `Y: symbol world`;
#   `world` again outputs, no display line) and the listbox (`L: 1 2 x`, `L: list a b`, `L: 7`, `L: 1 a 2 b`, a
#   lone symbol `L: symbol x`), each with its display line. A loadbang's `symbol ...` messages into a `[symbol]`'s
#   right inlet (it never outputs) name every symbol the events send, so they are in the plan's symbol table;
#   refused: a float and the unknown `nope` into the symbolatom, 5 atoms (past --max-host-atoms 4) and `nope` into
#   the listbox.
# - phg_vu: rms and peak through [r vin] / [r vpk], dB rounded to hundredths, one line of both; input refused.
# - phg_coal: three inputs in one block, one display line of the last; a change and change back, none.
# - phg_msg: `foo $1 $2` clicked posts `error: $2: argument number out of range` and sends `foo 0 0`; `bar 0`; a
#   click on the tgl is refused.
# - phg_unconn: an unconnected tgl and floatatom take their input and report it; nothing prints.
# - phg_gop: the tgl inside the graph-on-parent sub-patch is `1/0`.
# - phg_abs: two phg_inst instances, `0/0` / `0/2` and `1/0` / `1/2`, each printing under its argument.
# - phg_chain: [r x] -> hsl reports 30, then 300 (an inlet float is not clipped); loadbang -> [5( -> nbx, 5 in the
#   first block's report.
# - phg_set: `set 7` and `set 0` into an nbx, an hsl and a tgl: reported, nothing printed.
# - phg_same: a tgl with send == receive: its action outputs once (`Q: 1`, `R: 1`), the send only sets it; a host
#   float 5 to `same` sets it (`R: 5`, no `Q:`), reported.
# - phg_dead: a named symbolatom (`gui 0: `, the empty symbol, which pdlang's build never reports: its rows have no
#   trace check) beside a floatatom (`F: 3`, `gui 1: 3`).
# - phg_shr: a radio -> [r] -> sel -> messages -> [s shr-n] chain into two nbx on shr-n: each radio cell reports both
#   boxes (`gui 6: 22`, then `gui 7: 22`, box-index order); a user action on one nbx reports only that box; cell 2
#   (no `sel` case) reports only the radio.
# - phg_shrs: two nbx on one receive name, each with its own send name: a user action prints only on its box's send
#   (`A: 5`, `B: 7`); a host float 9 into the name through [r shr-go] -> [s shr-m] reaches both, newest-created first
#   (`B: 9`, `A: 9`).
# - phg_shrr: radios with the init flag clear start at their saved value, unclipped (`gui 0: 4`, `gui 11: 9`: 9 of 5
#   cells); the first one's cells feed two nbx on one receive name.
# - phg_shratom: two floatatoms on one receive and one send name: the load-time `; shr-a 3` sets both and prints
#   `A: 3` twice; a user action on one prints once and reports only that box.
# - phg_inirad, phg_inisl: value GUIs with their init flag set send their init value at load (`R: 3`, `V: 6`; `H: 63`,
#   `S: 19.685`, `N: 42`, a log hsl's `L: 30.7744`), which the first block reports; each then takes its user action
#   (a float past the hsl's range clipped: 200 -> `H: 127`).
# - phg_iniunc: init GUIs with no connection: the first block reports each init value (`gui 0: 63`, `gui 1: 42`,
#   `gui 2: 3`), not the slider's `x_min` or the lowering's 0.
# - phg_inilb: `[loadbang] -> [10(` into three init GUIs before them: each prints 10, then at its own load sends the
#   10 it holds again.
# - phg_ininame: init GUIs with a send name (into `[r]`s) and with a receive name a clicked `; phr 33` sets.
HOST_GUI.phg_bng := 1
HOST_GUI.phg_tgl := 1
HOST_GUI.phg_hsl := 1
HOST_GUI.phg_vsl := 1
HOST_GUI.phg_nbx := 1
HOST_GUI.phg_hradio := 1
HOST_GUI.phg_vradio := 1
HOST_GUI.phg_hdl := 1
HOST_GUI.phg_vdl := 1
HOST_GUI.phg_atoms := 1
HOST_GUI.phg_vu := 1
HOST_GUI.phg_coal := 1
HOST_GUI.phg_msg := 1
HOST_GUI.phg_unconn := 1
HOST_GUI.phg_gop := 1
HOST_GUI.phg_abs := 1
HOST_GUI.phg_chain := 1
HOST_GUI.phg_set := 1
HOST_GUI.phg_same := 1
HOST_GUI.phg_dead := 1
HOST_GUI.phg_shr := 1
HOST_GUI.phg_shrs := 1
HOST_GUI.phg_shrr := 1
HOST_GUI.phg_shratom := 1
HOST_GUI.phg_inirad := 1
HOST_GUI.phg_inisl := 1
HOST_GUI.phg_iniunc := 1
HOST_GUI.phg_inilb := 1
HOST_GUI.phg_ininame := 1

phg_bng-libpd phg_bng-pdlang: golden/libpd-gui/phg_bng.out
	exact $@ $^
	trace $@ $^

phg_tgl-libpd phg_tgl-pdlang: golden/libpd-gui/phg_tgl.out
	exact $@ $^
	trace $@ $^

phg_hsl-libpd phg_hsl-pdlang: golden/libpd-gui/phg_hsl.out
	exact $@ $^
	trace $@ $^

phg_vsl-libpd phg_vsl-pdlang: golden/libpd-gui/phg_vsl.out
	exact $@ $^
	trace $@ $^

phg_nbx-libpd phg_nbx-pdlang: golden/libpd-gui/phg_nbx.out
	exact $@ $^
	trace $@ $^

phg_hradio-libpd phg_hradio-pdlang: golden/libpd-gui/phg_hradio.out
	exact $@ $^
	trace $@ $^

phg_vradio-libpd phg_vradio-pdlang: golden/libpd-gui/phg_vradio.out
	exact $@ $^
	trace $@ $^

phg_hdl-libpd phg_hdl-pdlang: golden/libpd-gui/phg_hdl.out
	exact $@ $^
	trace $@ $^

phg_vdl-libpd phg_vdl-pdlang: golden/libpd-gui/phg_vdl.out
	exact $@ $^
	trace $@ $^

phg_atoms-libpd phg_atoms-pdlang: golden/libpd-gui/phg_atoms.out
	exact $@ $^
	trace $@ $^

phg_vu-libpd phg_vu-pdlang: golden/libpd-gui/phg_vu.out
	exact $@ $^
	trace $@ $^

phg_coal-libpd phg_coal-pdlang: golden/libpd-gui/phg_coal.out
	exact $@ $^
	trace $@ $^

phg_msg-libpd phg_msg-pdlang: golden/libpd-gui/phg_msg.out
	exact $@ $^
	trace $@ $^

phg_unconn-libpd phg_unconn-pdlang: golden/libpd-gui/phg_unconn.out
	exact $@ $^
	trace $@ $^

phg_gop-libpd phg_gop-pdlang: golden/libpd-gui/phg_gop.out
	exact $@ $^
	trace $@ $^

phg_abs-libpd phg_abs-pdlang: golden/libpd-gui/phg_abs.out
	exact $@ $^
	trace $@ $^

phg_chain-libpd phg_chain-pdlang: golden/libpd-gui/phg_chain.out
	exact $@ $^
	trace $@ $^

phg_set-libpd phg_set-pdlang: golden/libpd-gui/phg_set.out
	exact $@ $^
	trace $@ $^

phg_same-libpd phg_same-pdlang: golden/libpd-gui/phg_same.out
	exact $@ $^
	trace $@ $^

phg_shr-libpd phg_shr-pdlang: golden/libpd-gui/phg_shr.out
	exact $@ $^
	trace $@ $^

phg_shrs-libpd phg_shrs-pdlang: golden/libpd-gui/phg_shrs.out
	exact $@ $^
	trace $@ $^

phg_shrr-libpd phg_shrr-pdlang: golden/libpd-gui/phg_shrr.out
	exact $@ $^
	trace $@ $^

phg_shratom-libpd phg_shratom-pdlang: golden/libpd-gui/phg_shratom.out
	exact $@ $^
	trace $@ $^

phg_inirad-libpd phg_inirad-pdlang: golden/libpd-gui/phg_inirad.out
	exact $@ $^
	trace $@ $^

phg_inisl-libpd phg_inisl-pdlang: golden/libpd-gui/phg_inisl.out
	exact $@ $^
	trace $@ $^

phg_iniunc-libpd phg_iniunc-pdlang: golden/libpd-gui/phg_iniunc.out
	exact $@ $^
	trace $@ $^

phg_inilb-libpd phg_inilb-pdlang: golden/libpd-gui/phg_inilb.out
	exact $@ $^
	trace $@ $^

phg_ininame-libpd phg_ininame-pdlang: golden/libpd-gui/phg_ininame.out
	exact $@ $^
	trace $@ $^

# phg_dead: a listed box pdlang does not lower under the flag, a symbolatom with a send and a receive name (a named
# atom box is lowered as without the flag), beside a floatatom that works. The build succeeds with the
# `host-gui-box` warning naming the symbolatom's id (docs/CLI.md "Warnings"); its input is refused (`!0`), the
# floatatom's is taken. No trace check: the golden's first block reports the symbolatom's empty symbol (`gui 0: `),
# which pdlang's build never reports.
phg_dead-libpd phg_dead-pdlang: golden/libpd-gui/phg_dead.out
	exact $@ $^
	warned $@ $^ '`symbolatom` (object 0): listed box 0 (id `0`) takes no user action from the host (`pdlang_gui_input` on it answers 0) and never reports its displayed value (`pdlang_host_gui` is never called for it): pdlang does not lower this form of the box in this build [-Whost-gui-box]'
