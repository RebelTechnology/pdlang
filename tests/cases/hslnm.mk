# Named IEM GUIs with no effect of their own in libpd / pdlang mode (crates/pdlang-control/src/control/desugar.rs
# `desugar_gui`, docs/DESIGN-host-gui.md section 7): a GUI whose send name is its receive name, and one with no send
# name, beside a plain `[r $0-vol]` of the same name, the shape of rjlib's pd/soundoutput.pd. Pd's
# `iemgui_verify_snd_ne_rcv` (src/g_all_guis.c:201-209) clears `x_put_in2out` when the names are equal, so a float or
# `set` to the name only stores the GUI's value and a bang sends it to the name; with no send name the GUI outputs
# only on its outlet, which has no connection. The host sends to `1001-vol`, the root canvas's `$0-vol` (each row's
# `.events`); every patch's audio is a 440 Hz tone scaled by what `[r $0-vol]` receives.
#
# What each golden's trace holds:
# - hslnm_same: hsl, send == receive: `v: 0.5`, `v: 0.25`, `v: 1.5` (the host's floats; the GUI only stores them).
# - hslnm_empty: hsl, send `empty`: the same three lines.
# - hslnm_echo: hsl, send == receive: at load `[set 0.3( -> [s $0-vol]`: `v: set 0.3`; each bang from `go` to the
#   name: `v: bang` (the plain receive binds after the GUI, so Pd calls it first), then `v: <value>`, the GUI's
#   stored value sent to the name: 0.3, then 0.7 after the host's float.
# - hslnm_vsl, hslnm_nbx, hslnm_hradio, hslnm_vradio: the same bangs and host float 7.5 with no load-time `set`: the
#   first bang sends the class's start value with its init flag clear (vsl range 100..0: `x_min` 100; nbx range
#   5..100: 0 clipped to 5; hradio / vradio: the record's value, 3 / 2), the second 7.5 (stored unclipped).
hslnm_same-libpd hslnm_same-pdlang: golden/libpd/hslnm_same.out
	exact $@ $^
	trace $@ $^

hslnm_empty-libpd hslnm_empty-pdlang: golden/libpd/hslnm_empty.out
	exact $@ $^
	trace $@ $^

hslnm_echo-libpd hslnm_echo-pdlang: golden/libpd/hslnm_echo.out
	exact $@ $^
	trace $@ $^

hslnm_vsl-libpd hslnm_vsl-pdlang: golden/libpd/hslnm_vsl.out
	exact $@ $^
	trace $@ $^

hslnm_nbx-libpd hslnm_nbx-pdlang: golden/libpd/hslnm_nbx.out
	exact $@ $^
	trace $@ $^

hslnm_hradio-libpd hslnm_hradio-pdlang: golden/libpd/hslnm_hradio.out
	exact $@ $^
	trace $@ $^

hslnm_vradio-libpd hslnm_vradio-pdlang: golden/libpd/hslnm_vradio.out
	exact $@ $^
	trace $@ $^
