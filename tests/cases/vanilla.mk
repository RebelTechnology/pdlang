# Vanilla Pd 0.56-5's boxes: written by harness/forms/vanilla.py --rows (or --build) from a measurement that equals
# harness/forms/vanilla-0.56-5.tsv, never by hand (tests/README.md "Vanilla Pd's boxes"). One patch per probe of a box
# (patches/vanilla/pvan_<slug>.pd the box probe, _a its args probe, _q its queue probe) and one row per probe and mode,
# whose one check is the compile's result: `compiles`, or `refused` with the first error's whole message. Nothing
# renders: the family's rows compile only (COMPILE_ONLY), with the dropped-box warnings as errors (WERROR), every
# plain receive exposed (RECEIVE_ALL), as the inventory compiled them. tests/tools/validate.py holds each row to its
# tsv cell; a moved result is measured again with --rows (and the tsv with --build), never edited here.

RECEIVE_ALL.vanilla := 1
WERROR.vanilla := dropped-box dropped-unknown-class
COMPILE_ONLY.vanilla := 1

# [pd]
pvan_pd-hvcc:
	refused $@ $^ '`pd` (object 4): class `pd` is not lowered by pdlang; hvcc knows the class (PdParser.__PD_CLASSES / PdBinopObject), pdlang does not lower it yet'
pvan_pd-libpd pvan_pd-pdlang:
	refused $@ $^ '`pd` (object 4): class `pd` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_pd_a-hvcc pvan_pd_a-libpd pvan_pd_a-pdlang:
	compiles $@ $^

# [page]
pvan_page-hvcc pvan_page-libpd pvan_page-pdlang:
	refused $@ $^ '`page` (object 4): an unconnected, unnamed `page` box has no effect without input: dropped [-Werror,-Wdropped-box]'
pvan_page_a-hvcc:
	refused $@ $^ '`inlet~` (node 4): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'
pvan_page_a-libpd pvan_page_a-pdlang:
	compiles $@ $^
pvan_page_q-hvcc:
	refused $@ $^ '`inlet~` (node 4): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'

# [declare]
pvan_declare-hvcc pvan_declare-libpd pvan_declare-pdlang:
	compiles $@ $^
pvan_declare_a-hvcc pvan_declare_a-libpd pvan_declare_a-pdlang:
	compiles $@ $^

# [savestate]
pvan_savestate-hvcc:
	refused $@ $^ '`savestate` (object 4): class `savestate` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "savestate")'
pvan_savestate-libpd pvan_savestate-pdlang:
	refused $@ $^ '`savestate` (object 4): class `savestate` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_savestate_a-hvcc pvan_savestate_a-libpd pvan_savestate_a-pdlang:
	refused $@ $^ '`savestate` (object 4): is not a supported control target'
pvan_savestate_q-hvcc pvan_savestate_q-libpd pvan_savestate_q-pdlang:
	refused $@ $^ '`savestate` (object 4): is not lowered by the run-time control queue'

# [bng]
pvan_bng-hvcc pvan_bng-libpd pvan_bng-pdlang:
	compiles $@ $^
pvan_bng_a-hvcc pvan_bng_a-libpd pvan_bng_a-pdlang:
	compiles $@ $^

# [cnv]
pvan_cnv-hvcc pvan_cnv-libpd pvan_cnv-pdlang:
	compiles $@ $^
pvan_cnv_a-hvcc pvan_cnv_a-libpd pvan_cnv_a-pdlang:
	compiles $@ $^

# [my_canvas]
pvan_myx5fcanvas-hvcc:
	refused $@ $^ '`my_canvas` (object 4): an unconnected, unnamed `my_canvas` box has no effect without input: dropped [-Werror,-Wdropped-box]'
pvan_myx5fcanvas-libpd pvan_myx5fcanvas-pdlang:
	compiles $@ $^
pvan_myx5fcanvas_a-hvcc:
	refused $@ $^ '`my_canvas` (object 4): an unconnected, unnamed `my_canvas` box has no effect without input: dropped [-Werror,-Wdropped-box]'
pvan_myx5fcanvas_a-libpd pvan_myx5fcanvas_a-pdlang:
	compiles $@ $^
pvan_myx5fcanvas_q-hvcc:
	refused $@ $^ '`my_canvas` (object 4): an unconnected, unnamed `my_canvas` box has no effect without input: dropped [-Werror,-Wdropped-box]'

# [nbx]
pvan_nbx-hvcc:
	refused $@ $^ '`nbx` (object 4): class `nbx` is not lowered by pdlang; hvcc knows the class (libs/pd/nbx.pd), pdlang does not lower it yet'
pvan_nbx-libpd pvan_nbx-pdlang:
	compiles $@ $^
pvan_nbx_a-hvcc pvan_nbx_a-libpd pvan_nbx_a-pdlang:
	compiles $@ $^

# [my_numbox]
pvan_myx5fnumbox-hvcc:
	refused $@ $^ '`my_numbox` (object 4): class `my_numbox` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "my_numbox")'
pvan_myx5fnumbox-libpd pvan_myx5fnumbox-pdlang:
	compiles $@ $^
pvan_myx5fnumbox_a-hvcc:
	refused $@ $^ '`my_numbox` (object 4): is not a supported control target'
pvan_myx5fnumbox_a-libpd pvan_myx5fnumbox_a-pdlang:
	compiles $@ $^
pvan_myx5fnumbox_q-hvcc:
	refused $@ $^ '`my_numbox` (object 4): is not lowered by the run-time control queue'

# [hradio]
pvan_hradio-hvcc:
	refused $@ $^ '`hradio` (object 4): class `hradio` is not lowered by pdlang; hvcc knows the class (libs/pd/hradio.pd), pdlang does not lower it yet'
pvan_hradio-libpd pvan_hradio-pdlang:
	compiles $@ $^
pvan_hradio_a-hvcc pvan_hradio_a-libpd pvan_hradio_a-pdlang:
	compiles $@ $^

# [vradio]
pvan_vradio-hvcc:
	refused $@ $^ '`vradio` (object 4): class `vradio` is not lowered by pdlang; hvcc knows the class (libs/pd/vradio.pd), pdlang does not lower it yet'
pvan_vradio-libpd pvan_vradio-pdlang:
	compiles $@ $^
pvan_vradio_a-hvcc pvan_vradio_a-libpd pvan_vradio_a-pdlang:
	compiles $@ $^

# [rdb]
pvan_rdb-hvcc:
	refused $@ $^ '`rdb` (object 4): class `rdb` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "rdb")'
pvan_rdb-libpd pvan_rdb-pdlang:
	compiles $@ $^
pvan_rdb_a-hvcc:
	refused $@ $^ '`rdb` (object 4): is not a supported control target'
pvan_rdb_a-libpd pvan_rdb_a-pdlang:
	compiles $@ $^
pvan_rdb_q-hvcc:
	refused $@ $^ '`rdb` (object 4): is not lowered by the run-time control queue'

# [radiobut]
pvan_radiobut-hvcc:
	refused $@ $^ '`radiobut` (object 4): class `radiobut` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "radiobut")'
pvan_radiobut-libpd pvan_radiobut-pdlang:
	compiles $@ $^
pvan_radiobut_a-hvcc:
	refused $@ $^ '`radiobut` (object 4): is not a supported control target'
pvan_radiobut_a-libpd pvan_radiobut_a-pdlang:
	compiles $@ $^
pvan_radiobut_q-hvcc:
	refused $@ $^ '`radiobut` (object 4): is not lowered by the run-time control queue'

# [radiobutton]
pvan_radiobutton-hvcc:
	refused $@ $^ '`radiobutton` (object 4): class `radiobutton` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "radiobutton")'
pvan_radiobutton-libpd pvan_radiobutton-pdlang:
	compiles $@ $^
pvan_radiobutton_a-hvcc:
	refused $@ $^ '`radiobutton` (object 4): is not a supported control target'
pvan_radiobutton_a-libpd pvan_radiobutton_a-pdlang:
	compiles $@ $^
pvan_radiobutton_q-hvcc:
	refused $@ $^ '`radiobutton` (object 4): is not lowered by the run-time control queue'

# [hdl]
pvan_hdl-hvcc:
	refused $@ $^ '`hdl` (object 4): class `hdl` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "hdl")'
pvan_hdl-libpd pvan_hdl-pdlang:
	compiles $@ $^
pvan_hdl_a-hvcc:
	refused $@ $^ '`hdl` (object 4): is vanilla Pd'"'"'s old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / `vradio` send a float); pdlang does not lower it'
pvan_hdl_a-libpd pvan_hdl_a-pdlang:
	compiles $@ $^
pvan_hdl_q-hvcc:
	refused $@ $^ '`hdl` (object 4): is vanilla Pd'"'"'s old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / `vradio` send a float); pdlang does not lower it; the run-time control queue refuses it: control: `hdl` (object 4): is not lowered by the run-time control queue'

# [vdl]
pvan_vdl-hvcc:
	refused $@ $^ '`vdl` (object 4): class `vdl` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "vdl")'
pvan_vdl-libpd pvan_vdl-pdlang:
	compiles $@ $^
pvan_vdl_a-hvcc:
	refused $@ $^ '`vdl` (object 4): is vanilla Pd'"'"'s old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / `vradio` send a float); pdlang does not lower it'
pvan_vdl_a-libpd pvan_vdl_a-pdlang:
	compiles $@ $^
pvan_vdl_q-hvcc:
	refused $@ $^ '`vdl` (object 4): is vanilla Pd'"'"'s old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / `vradio` send a float); pdlang does not lower it; the run-time control queue refuses it: control: `vdl` (object 4): is not lowered by the run-time control queue'

# [hsl]
pvan_hsl-hvcc:
	refused $@ $^ '`hsl` (object 4): class `hsl` is not lowered by pdlang; hvcc knows the class (libs/pd/hsl.pd), pdlang does not lower it yet'
pvan_hsl-libpd pvan_hsl-pdlang:
	compiles $@ $^
pvan_hsl_a-hvcc pvan_hsl_a-libpd pvan_hsl_a-pdlang:
	compiles $@ $^

# [vsl]
pvan_vsl-hvcc:
	refused $@ $^ '`vsl` (object 4): class `vsl` is not lowered by pdlang; hvcc knows the class (libs/pd/vsl.pd), pdlang does not lower it yet'
pvan_vsl-libpd pvan_vsl-pdlang:
	compiles $@ $^
pvan_vsl_a-hvcc pvan_vsl_a-libpd pvan_vsl_a-pdlang:
	compiles $@ $^

# [hslider]
pvan_hslider-hvcc:
	refused $@ $^ '`hslider` (object 4): class `hslider` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "hslider")'
pvan_hslider-libpd pvan_hslider-pdlang:
	compiles $@ $^
pvan_hslider_a-hvcc:
	refused $@ $^ '`hslider` (object 4): runtime / host input is outside the static loadbang schedule'
pvan_hslider_a-libpd pvan_hslider_a-pdlang:
	compiles $@ $^
pvan_hslider_q-hvcc:
	refused $@ $^ '`hslider` (object 4): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `hslider` (object 4): host / runtime input is outside the run-time control queue'

# [vslider]
pvan_vslider-hvcc:
	refused $@ $^ '`vslider` (object 4): class `vslider` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "vslider")'
pvan_vslider-libpd pvan_vslider-pdlang:
	compiles $@ $^
pvan_vslider_a-hvcc:
	refused $@ $^ '`vslider` (object 4): runtime / host input is outside the static loadbang schedule'
pvan_vslider_a-libpd pvan_vslider_a-pdlang:
	compiles $@ $^
pvan_vslider_q-hvcc:
	refused $@ $^ '`vslider` (object 4): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `vslider` (object 4): host / runtime input is outside the run-time control queue'

# [tgl]
pvan_tgl-hvcc:
	refused $@ $^ '`tgl` (object 4): a `tgl` with a send / receive name is not lowered by pdlang; hvcc knows the class (libs/pd/tgl.pd)'
pvan_tgl-libpd pvan_tgl-pdlang:
	compiles $@ $^
pvan_tgl_a-hvcc pvan_tgl_a-libpd pvan_tgl_a-pdlang:
	compiles $@ $^

# [toggle]
pvan_toggle-hvcc:
	refused $@ $^ '`toggle` (object 4): class `toggle` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "toggle")'
pvan_toggle-libpd pvan_toggle-pdlang:
	compiles $@ $^
pvan_toggle_a-hvcc:
	refused $@ $^ '`toggle` (object 4): runtime / host input is outside the static loadbang schedule'
pvan_toggle_a-libpd pvan_toggle_a-pdlang:
	compiles $@ $^
pvan_toggle_q-hvcc:
	refused $@ $^ '`toggle` (object 4): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `toggle` (object 4): host / runtime input is outside the run-time control queue'

# [vu]
pvan_vu-hvcc:
	refused $@ $^ '`vu` (object 4): class `vu` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "vu")'
pvan_vu-libpd pvan_vu-pdlang:
	refused $@ $^ '`vu` (object 4): a message `vu` has no method for (Pd posts an error) is not lowered'
pvan_vu_a-hvcc:
	refused $@ $^ '`vu` (object 4): is not a supported control target'
pvan_vu_a-libpd pvan_vu_a-pdlang:
	compiles $@ $^
pvan_vu_q-hvcc:
	refused $@ $^ '`vu` (object 4): is not lowered by the run-time control queue'

# [inlet]
pvan_inlet-hvcc:
	refused $@ $^ '`inlet` (object 4): class `inlet` is not lowered by pdlang; hvcc knows the class (PdParser.__PD_CLASSES / PdBinopObject), pdlang does not lower it yet'
pvan_inlet-libpd pvan_inlet-pdlang:
	refused $@ $^ '`inlet` (object 4): class `inlet` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_inlet_a-hvcc pvan_inlet_a-libpd pvan_inlet_a-pdlang:
	compiles $@ $^

# [inlet~]
pvan_inlet_t-hvcc:
	refused $@ $^ '`inlet~` (object 4): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'
pvan_inlet_t-libpd pvan_inlet_t-pdlang:
	refused $@ $^ '`inlet~` (object 4): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch'"'"'s audio goes through `adc~` and `dac~`)'
pvan_inlet_t_a-hvcc pvan_inlet_t_a-libpd pvan_inlet_t_a-pdlang:
	compiles $@ $^

# [outlet]
pvan_outlet-hvcc:
	refused $@ $^ '`outlet` (object 4): class `outlet` is not lowered by pdlang; hvcc knows the class (PdParser.__PD_CLASSES / PdBinopObject), pdlang does not lower it yet'
pvan_outlet-libpd pvan_outlet-pdlang:
	refused $@ $^ '`outlet` (object 4): class `outlet` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_outlet_a-hvcc pvan_outlet_a-libpd pvan_outlet_a-pdlang:
	compiles $@ $^

# [outlet~]
pvan_outlet_t-hvcc:
	refused $@ $^ '`outlet~` (object 4): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'
pvan_outlet_t-libpd pvan_outlet_t-pdlang:
	refused $@ $^ '`outlet~` (object 4): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch'"'"'s audio goes through `adc~` and `dac~`)'
pvan_outlet_t_a-hvcc pvan_outlet_t_a-libpd pvan_outlet_t_a-pdlang:
	compiles $@ $^

# [struct]
pvan_struct-hvcc:
	refused $@ $^ '`struct` (object 4): class `struct` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "struct")'
pvan_struct-libpd pvan_struct-pdlang:
	refused $@ $^ '`struct` (object 4): class `struct` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_struct_a-hvcc pvan_struct_a-libpd pvan_struct_a-pdlang:
	refused $@ $^ '`struct` (object 4): is not a supported control target'
pvan_struct_q-hvcc pvan_struct_q-libpd pvan_struct_q-pdlang:
	refused $@ $^ '`struct` (object 4): is not lowered by the run-time control queue'

# [template]
pvan_template-hvcc:
	refused $@ $^ '`template` (object 4): class `template` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "template")'
pvan_template-libpd pvan_template-pdlang:
	refused $@ $^ '`template` (object 4): class `template` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_template_a-hvcc pvan_template_a-libpd pvan_template_a-pdlang:
	refused $@ $^ '`template` (object 4): is not a supported control target'
pvan_template_q-hvcc pvan_template_q-libpd pvan_template_q-pdlang:
	refused $@ $^ '`template` (object 4): is not lowered by the run-time control queue'

# [drawpolygon]
pvan_drawpolygon-hvcc:
	refused $@ $^ '`drawpolygon` (object 4): class `drawpolygon` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "drawpolygon")'
pvan_drawpolygon-libpd pvan_drawpolygon-pdlang:
	refused $@ $^ '`drawpolygon` (object 4): class `drawpolygon` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_drawpolygon_a-hvcc pvan_drawpolygon_a-libpd pvan_drawpolygon_a-pdlang:
	refused $@ $^ '`drawpolygon` (object 4): is not a supported control target'
pvan_drawpolygon_q-hvcc pvan_drawpolygon_q-libpd pvan_drawpolygon_q-pdlang:
	refused $@ $^ '`drawpolygon` (object 4): is not lowered by the run-time control queue'

# [drawcurve]
pvan_drawcurve-hvcc:
	refused $@ $^ '`drawcurve` (object 4): class `drawcurve` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "drawcurve")'
pvan_drawcurve-libpd pvan_drawcurve-pdlang:
	refused $@ $^ '`drawcurve` (object 4): class `drawcurve` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_drawcurve_a-hvcc pvan_drawcurve_a-libpd pvan_drawcurve_a-pdlang:
	refused $@ $^ '`drawcurve` (object 4): is not a supported control target'
pvan_drawcurve_q-hvcc pvan_drawcurve_q-libpd pvan_drawcurve_q-pdlang:
	refused $@ $^ '`drawcurve` (object 4): is not lowered by the run-time control queue'

# [filledpolygon]
pvan_filledpolygon-hvcc:
	refused $@ $^ '`filledpolygon` (object 4): class `filledpolygon` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "filledpolygon")'
pvan_filledpolygon-libpd pvan_filledpolygon-pdlang:
	refused $@ $^ '`filledpolygon` (object 4): class `filledpolygon` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_filledpolygon_a-hvcc pvan_filledpolygon_a-libpd pvan_filledpolygon_a-pdlang:
	refused $@ $^ '`filledpolygon` (object 4): is not a supported control target'
pvan_filledpolygon_q-hvcc pvan_filledpolygon_q-libpd pvan_filledpolygon_q-pdlang:
	refused $@ $^ '`filledpolygon` (object 4): is not lowered by the run-time control queue'

# [filledcurve]
pvan_filledcurve-hvcc:
	refused $@ $^ '`filledcurve` (object 4): class `filledcurve` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "filledcurve")'
pvan_filledcurve-libpd pvan_filledcurve-pdlang:
	refused $@ $^ '`filledcurve` (object 4): class `filledcurve` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_filledcurve_a-hvcc pvan_filledcurve_a-libpd pvan_filledcurve_a-pdlang:
	refused $@ $^ '`filledcurve` (object 4): is not a supported control target'
pvan_filledcurve_q-hvcc pvan_filledcurve_q-libpd pvan_filledcurve_q-pdlang:
	refused $@ $^ '`filledcurve` (object 4): is not lowered by the run-time control queue'

# [plot]
pvan_plot-hvcc:
	refused $@ $^ '`plot` (object 4): class `plot` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "plot")'
pvan_plot-libpd pvan_plot-pdlang:
	refused $@ $^ '`plot` (object 4): class `plot` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_plot_a-hvcc pvan_plot_a-libpd pvan_plot_a-pdlang:
	refused $@ $^ '`plot` (object 4): is not a supported control target'
pvan_plot_q-hvcc pvan_plot_q-libpd pvan_plot_q-pdlang:
	refused $@ $^ '`plot` (object 4): is not lowered by the run-time control queue'

# [drawtext]
pvan_drawtext-hvcc:
	refused $@ $^ '`drawtext` (object 4): class `drawtext` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "drawtext")'
pvan_drawtext-libpd pvan_drawtext-pdlang:
	refused $@ $^ '`drawtext` (object 4): class `drawtext` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_drawtext_a-hvcc pvan_drawtext_a-libpd pvan_drawtext_a-pdlang:
	refused $@ $^ '`drawtext` (object 4): is not a supported control target'
pvan_drawtext_q-hvcc pvan_drawtext_q-libpd pvan_drawtext_q-pdlang:
	refused $@ $^ '`drawtext` (object 4): is not lowered by the run-time control queue'

# [drawsymbol]
pvan_drawsymbol-hvcc:
	refused $@ $^ '`drawsymbol` (object 4): class `drawsymbol` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "drawsymbol")'
pvan_drawsymbol-libpd pvan_drawsymbol-pdlang:
	refused $@ $^ '`drawsymbol` (object 4): class `drawsymbol` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_drawsymbol_a-hvcc pvan_drawsymbol_a-libpd pvan_drawsymbol_a-pdlang:
	refused $@ $^ '`drawsymbol` (object 4): is not a supported control target'
pvan_drawsymbol_q-hvcc pvan_drawsymbol_q-libpd pvan_drawsymbol_q-pdlang:
	refused $@ $^ '`drawsymbol` (object 4): is not lowered by the run-time control queue'

# [drawnumber]
pvan_drawnumber-hvcc:
	refused $@ $^ '`drawnumber` (object 4): class `drawnumber` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "drawnumber")'
pvan_drawnumber-libpd pvan_drawnumber-pdlang:
	refused $@ $^ '`drawnumber` (object 4): class `drawnumber` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_drawnumber_a-hvcc pvan_drawnumber_a-libpd pvan_drawnumber_a-pdlang:
	refused $@ $^ '`drawnumber` (object 4): is not a supported control target'
pvan_drawnumber_q-hvcc pvan_drawnumber_q-libpd pvan_drawnumber_q-pdlang:
	refused $@ $^ '`drawnumber` (object 4): is not lowered by the run-time control queue'

# [pointer]
pvan_pointer-hvcc:
	refused $@ $^ '`pointer` (object 4): class `pointer` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "pointer")'
pvan_pointer-libpd pvan_pointer-pdlang:
	refused $@ $^ '`pointer` (object 4): class `pointer` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_pointer_a-hvcc pvan_pointer_a-libpd pvan_pointer_a-pdlang:
	refused $@ $^ '`pointer` (object 4): is not a supported control target'
pvan_pointer_q-hvcc pvan_pointer_q-libpd pvan_pointer_q-pdlang:
	refused $@ $^ '`pointer` (object 4): is not lowered by the run-time control queue'

# [vpointer]
pvan_vpointer-hvcc:
	refused $@ $^ '`vpointer` (object 4): class `vpointer` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "vpointer")'
pvan_vpointer-libpd pvan_vpointer-pdlang:
	refused $@ $^ '`vpointer` (object 4): class `vpointer` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_vpointer_a-hvcc pvan_vpointer_a-libpd pvan_vpointer_a-pdlang:
	refused $@ $^ '`vpointer` (object 4): is not a supported control target'
pvan_vpointer_q-hvcc pvan_vpointer_q-libpd pvan_vpointer_q-pdlang:
	refused $@ $^ '`vpointer` (object 4): is not lowered by the run-time control queue'

# [get]
pvan_get-hvcc:
	refused $@ $^ '`get` (object 4): class `get` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "get")'
pvan_get-libpd pvan_get-pdlang:
	refused $@ $^ '`get` (object 4): class `get` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_get_a-hvcc pvan_get_a-libpd pvan_get_a-pdlang:
	refused $@ $^ '`get` (object 4): is not a supported control target'
pvan_get_q-hvcc pvan_get_q-libpd pvan_get_q-pdlang:
	refused $@ $^ '`get` (object 4): is not lowered by the run-time control queue'

# [set]
pvan_set-hvcc:
	refused $@ $^ '`set` (object 4): class `set` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "set")'
pvan_set-libpd pvan_set-pdlang:
	refused $@ $^ '`set` (object 4): class `set` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_set_a-hvcc pvan_set_a-libpd pvan_set_a-pdlang:
	refused $@ $^ '`set` (object 4): is not a supported control target'
pvan_set_q-hvcc pvan_set_q-libpd pvan_set_q-pdlang:
	refused $@ $^ '`set` (object 4): is not lowered by the run-time control queue'

# [element]
pvan_element-hvcc:
	refused $@ $^ '`element` (object 4): class `element` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "element")'
pvan_element-libpd pvan_element-pdlang:
	refused $@ $^ '`element` (object 4): class `element` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_element_a-hvcc pvan_element_a-libpd pvan_element_a-pdlang:
	refused $@ $^ '`element` (object 4): is not a supported control target'
pvan_element_q-hvcc pvan_element_q-libpd pvan_element_q-pdlang:
	refused $@ $^ '`element` (object 4): is not lowered by the run-time control queue'

# [getsize]
pvan_getsize-hvcc:
	refused $@ $^ '`getsize` (object 4): class `getsize` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "getsize")'
pvan_getsize-libpd pvan_getsize-pdlang:
	refused $@ $^ '`getsize` (object 4): class `getsize` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_getsize_a-hvcc pvan_getsize_a-libpd pvan_getsize_a-pdlang:
	refused $@ $^ '`getsize` (object 4): is not a supported control target'
pvan_getsize_q-hvcc pvan_getsize_q-libpd pvan_getsize_q-pdlang:
	refused $@ $^ '`getsize` (object 4): is not lowered by the run-time control queue'

# [setsize]
pvan_setsize-hvcc:
	refused $@ $^ '`setsize` (object 4): class `setsize` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "setsize")'
pvan_setsize-libpd pvan_setsize-pdlang:
	refused $@ $^ '`setsize` (object 4): class `setsize` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_setsize_a-hvcc pvan_setsize_a-libpd pvan_setsize_a-pdlang:
	refused $@ $^ '`setsize` (object 4): is not a supported control target'
pvan_setsize_q-hvcc pvan_setsize_q-libpd pvan_setsize_q-pdlang:
	refused $@ $^ '`setsize` (object 4): is not lowered by the run-time control queue'

# [append]
pvan_append-hvcc:
	refused $@ $^ '`append` (object 4): class `append` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "append")'
pvan_append-libpd pvan_append-pdlang:
	refused $@ $^ '`append` (object 4): class `append` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_append_a-hvcc pvan_append_a-libpd pvan_append_a-pdlang:
	refused $@ $^ '`append` (object 4): is not a supported control target'
pvan_append_q-hvcc pvan_append_q-libpd pvan_append_q-pdlang:
	refused $@ $^ '`append` (object 4): is not lowered by the run-time control queue'

# [clone]
pvan_clone-hvcc:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "clone")'
pvan_clone-libpd pvan_clone-pdlang:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_clone_a-hvcc:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "clone")'
pvan_clone_a-libpd pvan_clone_a-pdlang:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_clone_q-hvcc:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "clone")'
pvan_clone_q-libpd pvan_clone_q-pdlang:
	refused $@ $^ '`clone` (object 4): class `clone` is not lowered by pdlang yet (a vanilla Pd class)'

# [mtof]
pvan_mtof-hvcc pvan_mtof-libpd pvan_mtof-pdlang:
	compiles $@ $^
pvan_mtof_a-hvcc pvan_mtof_a-libpd pvan_mtof_a-pdlang:
	compiles $@ $^

# [ftom]
pvan_ftom-hvcc pvan_ftom-libpd pvan_ftom-pdlang:
	compiles $@ $^
pvan_ftom_a-hvcc pvan_ftom_a-libpd pvan_ftom_a-pdlang:
	compiles $@ $^

# [powtodb]
pvan_powtodb-hvcc pvan_powtodb-libpd pvan_powtodb-pdlang:
	compiles $@ $^
pvan_powtodb_a-hvcc pvan_powtodb_a-libpd pvan_powtodb_a-pdlang:
	compiles $@ $^

# [rmstodb]
pvan_rmstodb-hvcc pvan_rmstodb-libpd pvan_rmstodb-pdlang:
	compiles $@ $^
pvan_rmstodb_a-hvcc pvan_rmstodb_a-libpd pvan_rmstodb_a-pdlang:
	compiles $@ $^

# [dbtopow]
pvan_dbtopow-hvcc pvan_dbtopow-libpd pvan_dbtopow-pdlang:
	compiles $@ $^
pvan_dbtopow_a-hvcc pvan_dbtopow_a-libpd pvan_dbtopow_a-pdlang:
	compiles $@ $^

# [dbtorms]
pvan_dbtorms-hvcc pvan_dbtorms-libpd pvan_dbtorms-pdlang:
	compiles $@ $^
pvan_dbtorms_a-hvcc pvan_dbtorms_a-libpd pvan_dbtorms_a-pdlang:
	compiles $@ $^

# [print]
pvan_print-hvcc pvan_print-libpd pvan_print-pdlang:
	compiles $@ $^
pvan_print_a-hvcc pvan_print_a-libpd pvan_print_a-pdlang:
	compiles $@ $^

# [trace]
pvan_trace-hvcc:
	refused $@ $^ '`trace` (object 4): class `trace` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "trace")'
pvan_trace-libpd pvan_trace-pdlang:
	compiles $@ $^
pvan_trace_a-hvcc:
	refused $@ $^ '`trace` (object 4): is not a supported control target'
pvan_trace_a-libpd pvan_trace_a-pdlang:
	compiles $@ $^
pvan_trace_q-hvcc:
	refused $@ $^ '`trace` (object 4): is not lowered by the run-time control queue'

# [int]
pvan_int-hvcc pvan_int-libpd pvan_int-pdlang:
	compiles $@ $^
pvan_int_a-hvcc pvan_int_a-libpd pvan_int_a-pdlang:
	compiles $@ $^

# [i]
pvan_i-hvcc pvan_i-libpd pvan_i-pdlang:
	compiles $@ $^
pvan_i_a-hvcc pvan_i_a-libpd pvan_i_a-pdlang:
	compiles $@ $^

# [f]
pvan_f-hvcc pvan_f-libpd pvan_f-pdlang:
	compiles $@ $^
pvan_f_a-hvcc pvan_f_a-libpd pvan_f_a-pdlang:
	compiles $@ $^

# [b]
pvan_b-hvcc pvan_b-libpd pvan_b-pdlang:
	compiles $@ $^
pvan_b_a-hvcc pvan_b_a-libpd pvan_b_a-pdlang:
	compiles $@ $^

# [send]
pvan_send-hvcc pvan_send-libpd pvan_send-pdlang:
	compiles $@ $^
pvan_send_a-hvcc pvan_send_a-libpd pvan_send_a-pdlang:
	compiles $@ $^

# [s]
pvan_s-hvcc pvan_s-libpd pvan_s-pdlang:
	compiles $@ $^
pvan_s_a-hvcc pvan_s_a-libpd pvan_s_a-pdlang:
	compiles $@ $^

# [receive]
pvan_receive-hvcc pvan_receive-libpd pvan_receive-pdlang:
	compiles $@ $^
pvan_receive_a-hvcc pvan_receive_a-libpd pvan_receive_a-pdlang:
	compiles $@ $^

# [r]
pvan_r-hvcc pvan_r-libpd pvan_r-pdlang:
	compiles $@ $^
pvan_r_a-hvcc pvan_r_a-libpd pvan_r_a-pdlang:
	compiles $@ $^

# [select]
pvan_select-hvcc pvan_select-libpd pvan_select-pdlang:
	compiles $@ $^
pvan_select_a-hvcc pvan_select_a-libpd pvan_select_a-pdlang:
	compiles $@ $^

# [sel]
pvan_sel-hvcc pvan_sel-libpd pvan_sel-pdlang:
	compiles $@ $^
pvan_sel_a-hvcc pvan_sel_a-libpd pvan_sel_a-pdlang:
	compiles $@ $^

# [route]
pvan_route-hvcc pvan_route-libpd pvan_route-pdlang:
	compiles $@ $^
pvan_route_a-hvcc pvan_route_a-libpd pvan_route_a-pdlang:
	compiles $@ $^

# [pack]
pvan_pack-hvcc pvan_pack-libpd pvan_pack-pdlang:
	compiles $@ $^
pvan_pack_a-hvcc pvan_pack_a-libpd pvan_pack_a-pdlang:
	compiles $@ $^

# [unpack]
pvan_unpack-hvcc pvan_unpack-libpd pvan_unpack-pdlang:
	compiles $@ $^
pvan_unpack_a-hvcc pvan_unpack_a-libpd pvan_unpack_a-pdlang:
	compiles $@ $^

# [trigger]
pvan_trigger-hvcc pvan_trigger-libpd pvan_trigger-pdlang:
	compiles $@ $^
pvan_trigger_a-hvcc pvan_trigger_a-libpd pvan_trigger_a-pdlang:
	compiles $@ $^

# [t]
pvan_t-hvcc pvan_t-libpd pvan_t-pdlang:
	compiles $@ $^
pvan_t_a-hvcc pvan_t_a-libpd pvan_t_a-pdlang:
	compiles $@ $^

# [spigot]
pvan_spigot-hvcc pvan_spigot-libpd pvan_spigot-pdlang:
	compiles $@ $^
pvan_spigot_a-hvcc pvan_spigot_a-libpd pvan_spigot_a-pdlang:
	compiles $@ $^

# [moses]
pvan_moses-hvcc pvan_moses-libpd pvan_moses-pdlang:
	compiles $@ $^
pvan_moses_a-hvcc pvan_moses_a-libpd pvan_moses_a-pdlang:
	compiles $@ $^

# [until]
pvan_until-hvcc pvan_until-libpd pvan_until-pdlang:
	compiles $@ $^
pvan_until_a-hvcc:
	compiles $@ $^
pvan_until_a-libpd pvan_until_a-pdlang:
	refused $@ $^ '`until` (object 4): a bang whose loop no bang into the right inlet stops within 100000 control messages at compile time (round 100000) is not supported by the static loadbang schedule (Pd loops until that bang; never stopped, Pd hangs)'
pvan_until_q-libpd pvan_until_q-pdlang:
	compiles $@ $^

# [makefilename]
pvan_makefilename-hvcc:
	refused $@ $^ '`makefilename` (object 4): class `makefilename` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "makefilename")'
pvan_makefilename-libpd pvan_makefilename-pdlang:
	refused $@ $^ '`makefilename` (object 4): a run-time input into `makefilename` whose values the queue'"'"'s interval analysis does not bound to a finite set (a float that may be unbounded, NaN or past the int range, or a symbol from an open source) is not lowered in libpd / pdlang mode'
pvan_makefilename_a-hvcc:
	refused $@ $^ '`makefilename` (object 4): value computation is not modelled by the static loadbang schedule'
pvan_makefilename_a-libpd pvan_makefilename_a-pdlang:
	compiles $@ $^
pvan_makefilename_q-hvcc:
	refused $@ $^ '`makefilename` (object 4): value computation is not modelled by the static loadbang schedule; the run-time control queue refuses it: control: `makefilename` (object 4): is not lowered by the run-time control queue'

# [swap]
pvan_swap-hvcc pvan_swap-libpd pvan_swap-pdlang:
	compiles $@ $^
pvan_swap_a-hvcc pvan_swap_a-libpd pvan_swap_a-pdlang:
	compiles $@ $^

# [fswap]
pvan_fswap-hvcc:
	refused $@ $^ '`fswap` (object 4): class `fswap` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fswap")'
pvan_fswap-libpd pvan_fswap-pdlang:
	compiles $@ $^
pvan_fswap_a-hvcc:
	refused $@ $^ '`fswap` (object 4): is not a supported control target'
pvan_fswap_a-libpd pvan_fswap_a-pdlang:
	compiles $@ $^
pvan_fswap_q-hvcc:
	refused $@ $^ '`fswap` (object 4): is not lowered by the run-time control queue'

# [change]
pvan_change-hvcc pvan_change-libpd pvan_change-pdlang:
	compiles $@ $^
pvan_change_a-hvcc pvan_change_a-libpd pvan_change_a-pdlang:
	compiles $@ $^

# [value]
pvan_value-hvcc:
	refused $@ $^ '`value` (object 4): class `value` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "value")'
pvan_value-libpd pvan_value-pdlang:
	refused $@ $^ '`value` (object 4): a message other than a symbol into a nameless `value`'"'"'s name inlet is not lowered in libpd / pdlang mode'
pvan_value_a-hvcc:
	refused $@ $^ '`value` (object 4): value computation is not modelled by the static loadbang schedule'
pvan_value_a-libpd pvan_value_a-pdlang:
	compiles $@ $^
pvan_value_q-hvcc:
	refused $@ $^ '`value` (object 4): value computation is not modelled by the static loadbang schedule; the run-time control queue refuses it: control: `value` (object 4): is not lowered by the run-time control queue'

# [v]
pvan_v-hvcc:
	refused $@ $^ '`v` (object 4): class `v` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "v")'
pvan_v-libpd pvan_v-pdlang:
	refused $@ $^ '`v` (object 4): a message other than a symbol into a nameless `value`'"'"'s name inlet is not lowered in libpd / pdlang mode'
pvan_v_a-hvcc:
	refused $@ $^ '`v` (object 4): value computation is not modelled by the static loadbang schedule'
pvan_v_a-libpd pvan_v_a-pdlang:
	compiles $@ $^
pvan_v_q-hvcc:
	refused $@ $^ '`v` (object 4): value computation is not modelled by the static loadbang schedule; the run-time control queue refuses it: control: `v` (object 4): is not lowered by the run-time control queue'

# [delay]
pvan_delay-hvcc pvan_delay-libpd pvan_delay-pdlang:
	compiles $@ $^
pvan_delay_a-hvcc pvan_delay_a-libpd pvan_delay_a-pdlang:
	compiles $@ $^

# [del]
pvan_del-hvcc pvan_del-libpd pvan_del-pdlang:
	compiles $@ $^
pvan_del_a-hvcc pvan_del_a-libpd pvan_del_a-pdlang:
	compiles $@ $^

# [metro]
pvan_metro-hvcc pvan_metro-libpd pvan_metro-pdlang:
	compiles $@ $^
pvan_metro_a-hvcc pvan_metro_a-libpd pvan_metro_a-pdlang:
	compiles $@ $^

# [line]
pvan_line-hvcc pvan_line-libpd pvan_line-pdlang:
	compiles $@ $^
pvan_line_a-hvcc pvan_line_a-libpd pvan_line_a-pdlang:
	compiles $@ $^

# [timer]
pvan_timer-hvcc pvan_timer-libpd pvan_timer-pdlang:
	compiles $@ $^
pvan_timer_a-hvcc pvan_timer_a-libpd pvan_timer_a-pdlang:
	compiles $@ $^

# [pipe]
pvan_pipe-hvcc pvan_pipe-libpd pvan_pipe-pdlang:
	compiles $@ $^
pvan_pipe_a-hvcc pvan_pipe_a-libpd pvan_pipe_a-pdlang:
	compiles $@ $^

# [+]
pvan_x2b-hvcc pvan_x2b-libpd pvan_x2b-pdlang:
	compiles $@ $^
pvan_x2b_a-hvcc pvan_x2b_a-libpd pvan_x2b_a-pdlang:
	compiles $@ $^

# [-]
pvan_x2d-hvcc pvan_x2d-libpd pvan_x2d-pdlang:
	compiles $@ $^
pvan_x2d_a-hvcc pvan_x2d_a-libpd pvan_x2d_a-pdlang:
	compiles $@ $^

# [*]
pvan_x2a-hvcc pvan_x2a-libpd pvan_x2a-pdlang:
	compiles $@ $^
pvan_x2a_a-hvcc pvan_x2a_a-libpd pvan_x2a_a-pdlang:
	compiles $@ $^

# [/]
pvan_x2f-hvcc pvan_x2f-libpd pvan_x2f-pdlang:
	compiles $@ $^
pvan_x2f_a-hvcc pvan_x2f_a-libpd pvan_x2f_a-pdlang:
	compiles $@ $^

# [pow]
pvan_pow-hvcc pvan_pow-libpd pvan_pow-pdlang:
	compiles $@ $^
pvan_pow_a-hvcc pvan_pow_a-libpd pvan_pow_a-pdlang:
	compiles $@ $^

# [max]
pvan_max-hvcc pvan_max-libpd pvan_max-pdlang:
	compiles $@ $^
pvan_max_a-hvcc pvan_max_a-libpd pvan_max_a-pdlang:
	compiles $@ $^

# [min]
pvan_min-hvcc pvan_min-libpd pvan_min-pdlang:
	compiles $@ $^
pvan_min_a-hvcc pvan_min_a-libpd pvan_min_a-pdlang:
	compiles $@ $^

# [log]
pvan_log-hvcc pvan_log-libpd pvan_log-pdlang:
	compiles $@ $^
pvan_log_a-hvcc:
	refused $@ $^ '`log` (object 4): a control unop takes no creation arg in hvcc (its libs/pd abstraction has no `$$1`), so one is not supported'
pvan_log_a-libpd pvan_log_a-pdlang:
	compiles $@ $^
pvan_log_q-hvcc:
	compiles $@ $^

# [==]
pvan_x3dx3d-hvcc pvan_x3dx3d-libpd pvan_x3dx3d-pdlang:
	compiles $@ $^
pvan_x3dx3d_a-hvcc pvan_x3dx3d_a-libpd pvan_x3dx3d_a-pdlang:
	compiles $@ $^

# [!=]
pvan_x21x3d-hvcc pvan_x21x3d-libpd pvan_x21x3d-pdlang:
	compiles $@ $^
pvan_x21x3d_a-hvcc pvan_x21x3d_a-libpd pvan_x21x3d_a-pdlang:
	compiles $@ $^

# [>]
pvan_x3e-hvcc pvan_x3e-libpd pvan_x3e-pdlang:
	compiles $@ $^
pvan_x3e_a-hvcc pvan_x3e_a-libpd pvan_x3e_a-pdlang:
	compiles $@ $^

# [<]
pvan_x3c-hvcc pvan_x3c-libpd pvan_x3c-pdlang:
	compiles $@ $^
pvan_x3c_a-hvcc pvan_x3c_a-libpd pvan_x3c_a-pdlang:
	compiles $@ $^

# [>=]
pvan_x3ex3d-hvcc pvan_x3ex3d-libpd pvan_x3ex3d-pdlang:
	compiles $@ $^
pvan_x3ex3d_a-hvcc pvan_x3ex3d_a-libpd pvan_x3ex3d_a-pdlang:
	compiles $@ $^

# [<=]
pvan_x3cx3d-hvcc pvan_x3cx3d-libpd pvan_x3cx3d-pdlang:
	compiles $@ $^
pvan_x3cx3d_a-hvcc pvan_x3cx3d_a-libpd pvan_x3cx3d_a-pdlang:
	compiles $@ $^

# [&]
pvan_x26-hvcc pvan_x26-libpd pvan_x26-pdlang:
	compiles $@ $^
pvan_x26_a-hvcc pvan_x26_a-libpd pvan_x26_a-pdlang:
	compiles $@ $^

# [&&]
pvan_x26x26-hvcc pvan_x26x26-libpd pvan_x26x26-pdlang:
	compiles $@ $^
pvan_x26x26_a-hvcc pvan_x26x26_a-libpd pvan_x26x26_a-pdlang:
	compiles $@ $^

# [|]
pvan_x7c-hvcc pvan_x7c-libpd pvan_x7c-pdlang:
	compiles $@ $^
pvan_x7c_a-hvcc pvan_x7c_a-libpd pvan_x7c_a-pdlang:
	compiles $@ $^

# [||]
pvan_x7cx7c-hvcc pvan_x7cx7c-libpd pvan_x7cx7c-pdlang:
	compiles $@ $^
pvan_x7cx7c_a-hvcc pvan_x7cx7c_a-libpd pvan_x7cx7c_a-pdlang:
	compiles $@ $^

# [<<]
pvan_x3cx3c-hvcc pvan_x3cx3c-libpd pvan_x3cx3c-pdlang:
	compiles $@ $^
pvan_x3cx3c_a-hvcc pvan_x3cx3c_a-libpd pvan_x3cx3c_a-pdlang:
	compiles $@ $^

# [>>]
pvan_x3ex3e-hvcc pvan_x3ex3e-libpd pvan_x3ex3e-pdlang:
	compiles $@ $^
pvan_x3ex3e_a-hvcc pvan_x3ex3e_a-libpd pvan_x3ex3e_a-pdlang:
	compiles $@ $^

# [%]
pvan_x25-hvcc pvan_x25-libpd pvan_x25-pdlang:
	compiles $@ $^
pvan_x25_a-hvcc pvan_x25_a-libpd pvan_x25_a-pdlang:
	compiles $@ $^

# [mod]
pvan_mod-hvcc pvan_mod-libpd pvan_mod-pdlang:
	compiles $@ $^
pvan_mod_a-hvcc pvan_mod_a-libpd pvan_mod_a-pdlang:
	compiles $@ $^

# [div]
pvan_div-hvcc pvan_div-libpd pvan_div-pdlang:
	compiles $@ $^
pvan_div_a-hvcc pvan_div_a-libpd pvan_div_a-pdlang:
	compiles $@ $^

# [sin]
pvan_sin-hvcc pvan_sin-libpd pvan_sin-pdlang:
	compiles $@ $^
pvan_sin_a-hvcc pvan_sin_a-libpd pvan_sin_a-pdlang:
	compiles $@ $^

# [cos]
pvan_cos-hvcc pvan_cos-libpd pvan_cos-pdlang:
	compiles $@ $^
pvan_cos_a-hvcc pvan_cos_a-libpd pvan_cos_a-pdlang:
	compiles $@ $^

# [tan]
pvan_tan-hvcc pvan_tan-libpd pvan_tan-pdlang:
	compiles $@ $^
pvan_tan_a-hvcc pvan_tan_a-libpd pvan_tan_a-pdlang:
	compiles $@ $^

# [atan]
pvan_atan-hvcc pvan_atan-libpd pvan_atan-pdlang:
	compiles $@ $^
pvan_atan_a-hvcc pvan_atan_a-libpd pvan_atan_a-pdlang:
	compiles $@ $^

# [atan2]
pvan_atan2-hvcc pvan_atan2-libpd pvan_atan2-pdlang:
	compiles $@ $^
pvan_atan2_a-hvcc pvan_atan2_a-libpd pvan_atan2_a-pdlang:
	compiles $@ $^

# [sqrt]
pvan_sqrt-hvcc pvan_sqrt-libpd pvan_sqrt-pdlang:
	compiles $@ $^
pvan_sqrt_a-hvcc pvan_sqrt_a-libpd pvan_sqrt_a-pdlang:
	compiles $@ $^

# [exp]
pvan_exp-hvcc pvan_exp-libpd pvan_exp-pdlang:
	compiles $@ $^
pvan_exp_a-hvcc pvan_exp_a-libpd pvan_exp_a-pdlang:
	compiles $@ $^

# [abs]
pvan_abs-hvcc pvan_abs-libpd pvan_abs-pdlang:
	compiles $@ $^
pvan_abs_a-hvcc pvan_abs_a-libpd pvan_abs_a-pdlang:
	compiles $@ $^

# [wrap]
pvan_wrap-hvcc pvan_wrap-libpd pvan_wrap-pdlang:
	compiles $@ $^
pvan_wrap_a-hvcc pvan_wrap_a-libpd pvan_wrap_a-pdlang:
	compiles $@ $^

# [clip]
pvan_clip-hvcc pvan_clip-libpd pvan_clip-pdlang:
	compiles $@ $^
pvan_clip_a-hvcc pvan_clip_a-libpd pvan_clip_a-pdlang:
	compiles $@ $^

# [array]
pvan_array-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array-libpd pvan_array-pdlang:
	refused $@ $^ '`array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode'
pvan_array_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_a-libpd pvan_array_a-pdlang:
	refused $@ $^ '`array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode'
pvan_array_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'
pvan_array_q-libpd pvan_array_q-pdlang:
	refused $@ $^ '`array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode'

# [table]
pvan_table-hvcc:
	refused $@ $^ '`table` (object 4): class `table` is not lowered by pdlang except as an unconnected box with a name (output-neutral in hvcc)'
pvan_table-libpd pvan_table-pdlang:
	refused $@ $^ '`table` (object 4): class `table` is not lowered by pdlang except as an unconnected box with a name'
pvan_table_a-hvcc pvan_table_a-libpd pvan_table_a-pdlang:
	compiles $@ $^

# [midiin]
pvan_midiin-hvcc pvan_midiin-libpd pvan_midiin-pdlang:
	compiles $@ $^
pvan_midiin_a-hvcc pvan_midiin_a-libpd pvan_midiin_a-pdlang:
	compiles $@ $^

# [sysexin]
pvan_sysexin-hvcc:
	refused $@ $^ '`sysexin` (object 4): class `sysexin` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "sysexin")'
pvan_sysexin-libpd pvan_sysexin-pdlang:
	refused $@ $^ '`sysexin` (object 4): class `sysexin` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_sysexin_a-hvcc pvan_sysexin_a-libpd pvan_sysexin_a-pdlang:
	refused $@ $^ '`sysexin` (object 4): is not a supported control source (loadbang, msg, t, del, bng)'
pvan_sysexin_q-hvcc:
	refused $@ $^ '`sysexin` (object 4): class `sysexin` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "sysexin")'
pvan_sysexin_q-libpd pvan_sysexin_q-pdlang:
	refused $@ $^ '`sysexin` (object 4): class `sysexin` is not lowered by pdlang yet (a vanilla Pd class)'

# [midirealtimein]
pvan_midirealtimein-hvcc pvan_midirealtimein-libpd pvan_midirealtimein-pdlang:
	compiles $@ $^
pvan_midirealtimein_a-hvcc pvan_midirealtimein_a-libpd pvan_midirealtimein_a-pdlang:
	compiles $@ $^

# [notein]
pvan_notein-hvcc pvan_notein-libpd pvan_notein-pdlang:
	compiles $@ $^
pvan_notein_a-hvcc pvan_notein_a-libpd pvan_notein_a-pdlang:
	compiles $@ $^

# [ctlin]
pvan_ctlin-hvcc pvan_ctlin-libpd pvan_ctlin-pdlang:
	compiles $@ $^
pvan_ctlin_a-hvcc pvan_ctlin_a-libpd pvan_ctlin_a-pdlang:
	compiles $@ $^

# [pgmin]
pvan_pgmin-hvcc pvan_pgmin-libpd pvan_pgmin-pdlang:
	compiles $@ $^
pvan_pgmin_a-hvcc pvan_pgmin_a-libpd pvan_pgmin_a-pdlang:
	compiles $@ $^

# [bendin]
pvan_bendin-hvcc pvan_bendin-libpd pvan_bendin-pdlang:
	compiles $@ $^
pvan_bendin_a-hvcc pvan_bendin_a-libpd pvan_bendin_a-pdlang:
	compiles $@ $^

# [touchin]
pvan_touchin-hvcc pvan_touchin-libpd pvan_touchin-pdlang:
	compiles $@ $^
pvan_touchin_a-hvcc pvan_touchin_a-libpd pvan_touchin_a-pdlang:
	compiles $@ $^

# [polytouchin]
pvan_polytouchin-hvcc pvan_polytouchin-libpd pvan_polytouchin-pdlang:
	compiles $@ $^
pvan_polytouchin_a-hvcc pvan_polytouchin_a-libpd pvan_polytouchin_a-pdlang:
	compiles $@ $^

# [midiout]
pvan_midiout-hvcc pvan_midiout-libpd pvan_midiout-pdlang:
	compiles $@ $^
pvan_midiout_a-hvcc pvan_midiout_a-libpd pvan_midiout_a-pdlang:
	compiles $@ $^

# [noteout]
pvan_noteout-hvcc pvan_noteout-libpd pvan_noteout-pdlang:
	compiles $@ $^
pvan_noteout_a-hvcc pvan_noteout_a-libpd pvan_noteout_a-pdlang:
	compiles $@ $^

# [ctlout]
pvan_ctlout-hvcc pvan_ctlout-libpd pvan_ctlout-pdlang:
	compiles $@ $^
pvan_ctlout_a-hvcc pvan_ctlout_a-libpd pvan_ctlout_a-pdlang:
	compiles $@ $^

# [pgmout]
pvan_pgmout-hvcc pvan_pgmout-libpd pvan_pgmout-pdlang:
	compiles $@ $^
pvan_pgmout_a-hvcc pvan_pgmout_a-libpd pvan_pgmout_a-pdlang:
	compiles $@ $^

# [bendout]
pvan_bendout-hvcc pvan_bendout-libpd pvan_bendout-pdlang:
	compiles $@ $^
pvan_bendout_a-hvcc pvan_bendout_a-libpd pvan_bendout_a-pdlang:
	compiles $@ $^

# [touchout]
pvan_touchout-hvcc pvan_touchout-libpd pvan_touchout-pdlang:
	compiles $@ $^
pvan_touchout_a-hvcc pvan_touchout_a-libpd pvan_touchout_a-pdlang:
	compiles $@ $^

# [polytouchout]
pvan_polytouchout-hvcc pvan_polytouchout-libpd pvan_polytouchout-pdlang:
	compiles $@ $^
pvan_polytouchout_a-hvcc pvan_polytouchout_a-libpd pvan_polytouchout_a-pdlang:
	compiles $@ $^

# [makenote]
pvan_makenote-hvcc pvan_makenote-libpd pvan_makenote-pdlang:
	compiles $@ $^
pvan_makenote_a-hvcc pvan_makenote_a-libpd pvan_makenote_a-pdlang:
	compiles $@ $^

# [stripnote]
pvan_stripnote-hvcc pvan_stripnote-libpd pvan_stripnote-pdlang:
	compiles $@ $^
pvan_stripnote_a-hvcc pvan_stripnote_a-libpd pvan_stripnote_a-pdlang:
	compiles $@ $^

# [poly]
pvan_poly-hvcc pvan_poly-libpd pvan_poly-pdlang:
	compiles $@ $^
pvan_poly_a-hvcc pvan_poly_a-libpd pvan_poly_a-pdlang:
	compiles $@ $^

# [bag]
pvan_bag-hvcc:
	refused $@ $^ '`bag` (object 4): class `bag` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "bag")'
pvan_bag-libpd pvan_bag-pdlang:
	compiles $@ $^
pvan_bag_a-hvcc:
	refused $@ $^ '`bag` (object 4): is not a supported control target'
pvan_bag_a-libpd pvan_bag_a-pdlang:
	compiles $@ $^
pvan_bag_q-hvcc:
	refused $@ $^ '`bag` (object 4): is not lowered by the run-time control queue'

# [random]
pvan_random-hvcc pvan_random-libpd pvan_random-pdlang:
	compiles $@ $^
pvan_random_a-hvcc pvan_random_a-libpd pvan_random_a-pdlang:
	compiles $@ $^

# [loadbang]
pvan_loadbang-hvcc pvan_loadbang-libpd pvan_loadbang-pdlang:
	compiles $@ $^
pvan_loadbang_a-hvcc pvan_loadbang_a-libpd pvan_loadbang_a-pdlang:
	compiles $@ $^

# [namecanvas]
pvan_namecanvas-hvcc:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "namecanvas")'
pvan_namecanvas-libpd pvan_namecanvas-pdlang:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_namecanvas_a-hvcc:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "namecanvas")'
pvan_namecanvas_a-libpd pvan_namecanvas_a-pdlang:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_namecanvas_q-hvcc:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "namecanvas")'
pvan_namecanvas_q-libpd pvan_namecanvas_q-pdlang:
	refused $@ $^ '`namecanvas` (object 4): class `namecanvas` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'

# [cputime]
pvan_cputime-hvcc:
	refused $@ $^ '`cputime` (object 4): class `cputime` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "cputime")'
pvan_cputime-libpd pvan_cputime-pdlang:
	refused $@ $^ '`cputime` (object 4): class `cputime` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_cputime_a-hvcc pvan_cputime_a-libpd pvan_cputime_a-pdlang:
	refused $@ $^ '`cputime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule'
pvan_cputime_q-hvcc pvan_cputime_q-libpd pvan_cputime_q-pdlang:
	refused $@ $^ '`cputime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule; the run-time control queue refuses it: control: `cputime` (object 4): is not lowered by the run-time control queue'

# [realtime]
pvan_realtime-hvcc:
	refused $@ $^ '`realtime` (object 4): class `realtime` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "realtime")'
pvan_realtime-libpd pvan_realtime-pdlang:
	refused $@ $^ '`realtime` (object 4): class `realtime` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_realtime_a-hvcc pvan_realtime_a-libpd pvan_realtime_a-pdlang:
	refused $@ $^ '`realtime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule'
pvan_realtime_q-hvcc pvan_realtime_q-libpd pvan_realtime_q-pdlang:
	refused $@ $^ '`realtime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule; the run-time control queue refuses it: control: `realtime` (object 4): is not lowered by the run-time control queue'

# [oscparse]
pvan_oscparse-hvcc:
	refused $@ $^ '`oscparse` (object 4): class `oscparse` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "oscparse")'
pvan_oscparse-libpd pvan_oscparse-pdlang:
	refused $@ $^ '`oscparse` (object 4): class `oscparse` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_oscparse_a-hvcc pvan_oscparse_a-libpd pvan_oscparse_a-pdlang:
	refused $@ $^ '`oscparse` (object 4): is not a supported control target'
pvan_oscparse_q-hvcc pvan_oscparse_q-libpd pvan_oscparse_q-pdlang:
	refused $@ $^ '`oscparse` (object 4): is not lowered by the run-time control queue'

# [oscformat]
pvan_oscformat-hvcc:
	refused $@ $^ '`oscformat` (object 4): class `oscformat` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "oscformat")'
pvan_oscformat-libpd pvan_oscformat-pdlang:
	refused $@ $^ '`oscformat` (object 4): class `oscformat` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_oscformat_a-hvcc pvan_oscformat_a-libpd pvan_oscformat_a-pdlang:
	refused $@ $^ '`oscformat` (object 4): is not a supported control target'
pvan_oscformat_q-hvcc pvan_oscformat_q-libpd pvan_oscformat_q-pdlang:
	refused $@ $^ '`oscformat` (object 4): is not lowered by the run-time control queue'

# [fudiparse]
pvan_fudiparse-hvcc:
	refused $@ $^ '`fudiparse` (object 4): class `fudiparse` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fudiparse")'
pvan_fudiparse-libpd pvan_fudiparse-pdlang:
	refused $@ $^ '`fudiparse` (object 4): class `fudiparse` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_fudiparse_a-hvcc pvan_fudiparse_a-libpd pvan_fudiparse_a-pdlang:
	refused $@ $^ '`fudiparse` (object 4): is not a supported control target'
pvan_fudiparse_q-hvcc pvan_fudiparse_q-libpd pvan_fudiparse_q-pdlang:
	refused $@ $^ '`fudiparse` (object 4): is not lowered by the run-time control queue'

# [fudiformat]
pvan_fudiformat-hvcc:
	refused $@ $^ '`fudiformat` (object 4): class `fudiformat` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fudiformat")'
pvan_fudiformat-libpd pvan_fudiformat-pdlang:
	refused $@ $^ '`fudiformat` (object 4): class `fudiformat` is not lowered by pdlang yet (a vanilla Pd class)'
pvan_fudiformat_a-hvcc pvan_fudiformat_a-libpd pvan_fudiformat_a-pdlang:
	refused $@ $^ '`fudiformat` (object 4): is not a supported control target'
pvan_fudiformat_q-hvcc pvan_fudiformat_q-libpd pvan_fudiformat_q-pdlang:
	refused $@ $^ '`fudiformat` (object 4): is not lowered by the run-time control queue'

# [netsend]
pvan_netsend-hvcc:
	refused $@ $^ '`netsend` (object 4): class `netsend` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "netsend")'
pvan_netsend-libpd pvan_netsend-pdlang:
	refused $@ $^ '`netsend` (object 4): class `netsend` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_netsend_a-hvcc pvan_netsend_a-libpd pvan_netsend_a-pdlang:
	refused $@ $^ '`netsend` (object 4): is not a supported control target'
pvan_netsend_q-hvcc pvan_netsend_q-libpd pvan_netsend_q-pdlang:
	refused $@ $^ '`netsend` (object 4): is not lowered by the run-time control queue'

# [netreceive]
pvan_netreceive-hvcc:
	refused $@ $^ '`netreceive` (object 4): class `netreceive` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "netreceive")'
pvan_netreceive-libpd pvan_netreceive-pdlang:
	refused $@ $^ '`netreceive` (object 4): class `netreceive` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_netreceive_a-hvcc pvan_netreceive_a-libpd pvan_netreceive_a-pdlang:
	refused $@ $^ '`netreceive` (object 4): is not a supported control target'
pvan_netreceive_q-hvcc pvan_netreceive_q-libpd pvan_netreceive_q-pdlang:
	refused $@ $^ '`netreceive` (object 4): is not lowered by the run-time control queue'

# [file]
pvan_file-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file-libpd pvan_file-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_a-hvcc pvan_file_a-libpd pvan_file_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_q-hvcc pvan_file_q-libpd pvan_file_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [text]
pvan_text-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text-libpd pvan_text-pdlang:
	refused $@ $^ '`text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `text define` only `click` / `close` here) is not lowered in libpd / pdlang mode'
pvan_text_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_a-libpd pvan_text_a-pdlang:
	compiles $@ $^
pvan_text_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [qlist]
pvan_qlist-hvcc:
	refused $@ $^ '`qlist` (object 4): class `qlist` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "qlist")'
pvan_qlist-libpd pvan_qlist-pdlang:
	refused $@ $^ '`qlist` (object 4): class `qlist` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_qlist_a-hvcc pvan_qlist_a-libpd pvan_qlist_a-pdlang:
	refused $@ $^ '`qlist` (object 4): is not a supported control target'
pvan_qlist_q-hvcc pvan_qlist_q-libpd pvan_qlist_q-pdlang:
	refused $@ $^ '`qlist` (object 4): is not lowered by the run-time control queue'

# [textfile]
pvan_textfile-hvcc:
	refused $@ $^ '`textfile` (object 4): class `textfile` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "textfile")'
pvan_textfile-libpd pvan_textfile-pdlang:
	refused $@ $^ '`textfile` (object 4): class `textfile` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_textfile_a-hvcc pvan_textfile_a-libpd pvan_textfile_a-pdlang:
	refused $@ $^ '`textfile` (object 4): is not a supported control target'
pvan_textfile_q-hvcc pvan_textfile_q-libpd pvan_textfile_q-pdlang:
	refused $@ $^ '`textfile` (object 4): is not lowered by the run-time control queue'

# [openpanel]
pvan_openpanel-hvcc:
	refused $@ $^ '`openpanel` (object 4): class `openpanel` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "openpanel")'
pvan_openpanel-libpd pvan_openpanel-pdlang:
	compiles $@ $^
pvan_openpanel_a-hvcc:
	refused $@ $^ '`openpanel` (object 4): is not a supported control target'
pvan_openpanel_a-libpd pvan_openpanel_a-pdlang:
	compiles $@ $^
pvan_openpanel_q-hvcc:
	refused $@ $^ '`openpanel` (object 4): is not lowered by the run-time control queue'

# [savepanel]
pvan_savepanel-hvcc:
	refused $@ $^ '`savepanel` (object 4): class `savepanel` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "savepanel")'
pvan_savepanel-libpd pvan_savepanel-pdlang:
	refused $@ $^ '`savepanel` (object 4): class `savepanel` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_savepanel_a-hvcc pvan_savepanel_a-libpd pvan_savepanel_a-pdlang:
	refused $@ $^ '`savepanel` (object 4): is not a supported control target'
pvan_savepanel_q-hvcc pvan_savepanel_q-libpd pvan_savepanel_q-pdlang:
	refused $@ $^ '`savepanel` (object 4): is not lowered by the run-time control queue'

# [key]
pvan_key-hvcc:
	refused $@ $^ '`key` (object 4): class `key` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "key")'
pvan_key-libpd pvan_key-pdlang:
	compiles $@ $^
pvan_key_a-hvcc:
	refused $@ $^ '`key` (object 4): runtime / host input is outside the static loadbang schedule'
pvan_key_a-libpd pvan_key_a-pdlang:
	compiles $@ $^
pvan_key_q-hvcc:
	refused $@ $^ '`key` (object 4): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `key` (object 4): host / runtime input is outside the run-time control queue'

# [keyup]
pvan_keyup-hvcc:
	refused $@ $^ '`keyup` (object 4): class `keyup` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "keyup")'
pvan_keyup-libpd pvan_keyup-pdlang:
	compiles $@ $^
pvan_keyup_a-hvcc:
	refused $@ $^ '`keyup` (object 4): runtime / host input is outside the static loadbang schedule'
pvan_keyup_a-libpd pvan_keyup_a-pdlang:
	compiles $@ $^
pvan_keyup_q-hvcc:
	refused $@ $^ '`keyup` (object 4): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `keyup` (object 4): host / runtime input is outside the run-time control queue'

# [keyname]
pvan_keyname-hvcc:
	refused $@ $^ '`keyname` (object 4): class `keyname` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "keyname")'
pvan_keyname-libpd pvan_keyname-pdlang:
	compiles $@ $^
pvan_keyname_a-hvcc:
	refused $@ $^ '`keyname` (object 4): is not a supported control source (loadbang, msg, t, del, bng)'
pvan_keyname_a-libpd pvan_keyname_a-pdlang:
	compiles $@ $^
pvan_keyname_q-hvcc:
	refused $@ $^ '`keyname` (object 4): class `keyname` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "keyname")'

# [pdcontrol]
pvan_pdcontrol-hvcc:
	refused $@ $^ '`pdcontrol` (object 4): class `pdcontrol` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "pdcontrol")'
pvan_pdcontrol-libpd pvan_pdcontrol-pdlang:
	refused $@ $^ '`pdcontrol` (object 4): class `pdcontrol` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_pdcontrol_a-hvcc pvan_pdcontrol_a-libpd pvan_pdcontrol_a-pdlang:
	refused $@ $^ '`pdcontrol` (object 4): is not a supported control target'
pvan_pdcontrol_q-hvcc pvan_pdcontrol_q-libpd pvan_pdcontrol_q-pdlang:
	refused $@ $^ '`pdcontrol` (object 4): is not lowered by the run-time control queue'

# [scalar]
pvan_scalar-hvcc:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "scalar")'
pvan_scalar-libpd pvan_scalar-pdlang:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_scalar_a-hvcc pvan_scalar_a-libpd pvan_scalar_a-pdlang:
	refused $@ $^ '`scalar` (object 4): is not a supported control target'
pvan_scalar_q-hvcc pvan_scalar_q-libpd pvan_scalar_q-pdlang:
	refused $@ $^ '`scalar` (object 4): is not lowered by the run-time control queue'

# [expr]
pvan_expr-hvcc:
	refused $@ $^ '`expr` (object 4): expr: an empty expression (hvcc: "Empty expression")'
pvan_expr-libpd pvan_expr-pdlang:
	refused $@ $^ '`expr` (object 4): expr: an empty expression'
pvan_expr_a-hvcc pvan_expr_a-libpd pvan_expr_a-pdlang:
	compiles $@ $^

# [expr~]
pvan_expr_t-hvcc:
	refused $@ $^ '`expr~` (object 4): an empty expression (hvcc: "Empty expression")'
pvan_expr_t-libpd pvan_expr_t-pdlang:
	refused $@ $^ '`expr~` (object 4): an empty expression'
pvan_expr_t_a-hvcc pvan_expr_t_a-libpd pvan_expr_t_a-pdlang:
	compiles $@ $^

# [fexpr~]
pvan_fexpr_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fexpr~'"'"': pdlang does not lower it yet'
pvan_fexpr_t-libpd pvan_fexpr_t-pdlang:
	refused $@ $^ '`fexpr~` (object 4): an empty expression'
pvan_fexpr_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fexpr~'"'"': pdlang does not lower it yet'
pvan_fexpr_t_a-libpd pvan_fexpr_t_a-pdlang:
	compiles $@ $^
pvan_fexpr_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fexpr~'"'"': pdlang does not lower it yet'

# [+~]
pvan_x2b_t-hvcc pvan_x2b_t-libpd pvan_x2b_t-pdlang:
	compiles $@ $^
pvan_x2b_t_a-hvcc pvan_x2b_t_a-libpd pvan_x2b_t_a-pdlang:
	compiles $@ $^

# [-~]
pvan_x2d_t-hvcc pvan_x2d_t-libpd pvan_x2d_t-pdlang:
	compiles $@ $^
pvan_x2d_t_a-hvcc pvan_x2d_t_a-libpd pvan_x2d_t_a-pdlang:
	compiles $@ $^

# [*~]
pvan_x2a_t-hvcc pvan_x2a_t-libpd pvan_x2a_t-pdlang:
	compiles $@ $^
pvan_x2a_t_a-hvcc pvan_x2a_t_a-libpd pvan_x2a_t_a-pdlang:
	compiles $@ $^

# [/~]
pvan_x2f_t-hvcc pvan_x2f_t-libpd pvan_x2f_t-pdlang:
	compiles $@ $^
pvan_x2f_t_a-hvcc pvan_x2f_t_a-libpd pvan_x2f_t_a-pdlang:
	compiles $@ $^

# [max~]
pvan_max_t-hvcc pvan_max_t-libpd pvan_max_t-pdlang:
	compiles $@ $^
pvan_max_t_a-hvcc pvan_max_t_a-libpd pvan_max_t_a-pdlang:
	compiles $@ $^

# [min~]
pvan_min_t-hvcc pvan_min_t-libpd pvan_min_t-pdlang:
	compiles $@ $^
pvan_min_t_a-hvcc pvan_min_t_a-libpd pvan_min_t_a-pdlang:
	compiles $@ $^

# [log~]
pvan_log_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'log~'"'"': pdlang does not lower it yet'
pvan_log_t-libpd pvan_log_t-pdlang:
	compiles $@ $^
pvan_log_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'log~'"'"': pdlang does not lower it yet'
pvan_log_t_a-libpd pvan_log_t_a-pdlang:
	compiles $@ $^
pvan_log_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'log~'"'"': pdlang does not lower it yet'

# [pow~]
pvan_pow_t-hvcc pvan_pow_t-libpd pvan_pow_t-pdlang:
	compiles $@ $^
pvan_pow_t_a-hvcc pvan_pow_t_a-libpd pvan_pow_t_a-pdlang:
	compiles $@ $^

# [tabwrite~]
pvan_tabwrite_t-hvcc:
	refused $@ $^ '`tabwrite~` (object 4): pdlang lowers `tabwrite~` in hvcc mode only as the one writer of a patch table, at the top level, whose readers all run before it or all after it in hvcc'"'"'s signal order: it names no table'
pvan_tabwrite_t-libpd pvan_tabwrite_t-pdlang:
	compiles $@ $^
pvan_tabwrite_t_a-hvcc pvan_tabwrite_t_a-libpd pvan_tabwrite_t_a-pdlang:
	compiles $@ $^

# [tabplay~]
pvan_tabplay_t-hvcc pvan_tabplay_t-libpd pvan_tabplay_t-pdlang:
	refused $@ $^ '`tabplay~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `tabwrite~` after its readers: it names no table (Pd outputs zeros and reports no such array)'
pvan_tabplay_t_a-hvcc pvan_tabplay_t_a-libpd pvan_tabplay_t_a-pdlang:
	compiles $@ $^

# [tabread~]
pvan_tabread_t-hvcc:
	refused $@ $^ '`tabread~` (object 4): pdlang lowers `tabread~` / `tabread4~` in hvcc mode only over a patch table nothing writes, with no message into the reader: it names no table'
pvan_tabread_t-libpd pvan_tabread_t-pdlang:
	refused $@ $^ '`tabread~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `tabwrite~` after its readers: it names no table (Pd outputs zeros and reports no such array)'
pvan_tabread_t_a-hvcc pvan_tabread_t_a-libpd pvan_tabread_t_a-pdlang:
	compiles $@ $^

# [tabread4~]
pvan_tabread4_t-hvcc:
	refused $@ $^ '`tabread4~` (object 4): pdlang lowers `tabread~` / `tabread4~` in hvcc mode only over a patch table nothing writes, with no message into the reader: it names no table'
pvan_tabread4_t-libpd pvan_tabread4_t-pdlang:
	refused $@ $^ '`tabread4~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `tabwrite~` after its readers: it names no table (Pd outputs zeros and reports no such array)'
pvan_tabread4_t_a-hvcc pvan_tabread4_t_a-libpd pvan_tabread4_t_a-pdlang:
	compiles $@ $^

# [tabsend~]
pvan_tabsend_t-hvcc:
	refused $@ $^ '`tabsend~` (object 4): class `tabsend~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "tabsend~")'
pvan_tabsend_t-libpd pvan_tabsend_t-pdlang:
	compiles $@ $^
pvan_tabsend_t_a-hvcc:
	refused $@ $^ '`tabsend~` (object 4): class `tabsend~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "tabsend~")'
pvan_tabsend_t_a-libpd pvan_tabsend_t_a-pdlang:
	compiles $@ $^
pvan_tabsend_t_q-hvcc:
	refused $@ $^ '`tabsend~` (object 4): class `tabsend~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "tabsend~")'

# [tabreceive~]
pvan_tabreceive_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'tabreceive~'"'"': pdlang does not lower it yet'
pvan_tabreceive_t-libpd pvan_tabreceive_t-pdlang:
	refused $@ $^ '`tabreceive~` (object 4): pdlang lowers `tabreceive~` in libpd and pdlang mode only over a patch table that nothing writes: a message from object 0 reaches its inlet (its only method is `set`: a float, bang or list into it is a Pd error)'
pvan_tabreceive_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'tabreceive~'"'"': pdlang does not lower it yet'
pvan_tabreceive_t_a-libpd pvan_tabreceive_t_a-pdlang:
	compiles $@ $^
pvan_tabreceive_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'tabreceive~'"'"': pdlang does not lower it yet'

# [tabread]
pvan_tabread-hvcc:
	refused $@ $^ '`tabread` (object 4): class `tabread` is not lowered by pdlang; hvcc knows the class (libs/pd/tabread.pd), pdlang does not lower it yet'
pvan_tabread-libpd pvan_tabread-pdlang:
	refused $@ $^ '`tabread` (object 4): `tabread` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_tabread_a-hvcc pvan_tabread_a-libpd pvan_tabread_a-pdlang:
	compiles $@ $^

# [tabread4]
pvan_tabread4-hvcc:
	refused $@ $^ '`tabread4` (object 4): class `tabread4` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "tabread4")'
pvan_tabread4-libpd pvan_tabread4-pdlang:
	refused $@ $^ '`tabread4` (object 4): `tabread4` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_tabread4_a-hvcc:
	refused $@ $^ '`tabread4` (object 4): is not a supported control target'
pvan_tabread4_a-libpd pvan_tabread4_a-pdlang:
	compiles $@ $^
pvan_tabread4_q-hvcc:
	refused $@ $^ '`tabread4` (object 4): is not lowered by the run-time control queue'

# [tabwrite]
pvan_tabwrite-hvcc:
	refused $@ $^ '`tabwrite` (object 4): class `tabwrite` is not lowered by pdlang; hvcc knows the class (libs/pd/tabwrite.pd), pdlang does not lower it yet'
pvan_tabwrite-libpd pvan_tabwrite-pdlang:
	refused $@ $^ '`tabwrite` (object 4): `tabwrite` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_tabwrite_a-hvcc pvan_tabwrite_a-libpd pvan_tabwrite_a-pdlang:
	compiles $@ $^

# [sig~]
pvan_sig_t-hvcc pvan_sig_t-libpd pvan_sig_t-pdlang:
	compiles $@ $^
pvan_sig_t_a-hvcc pvan_sig_t_a-libpd pvan_sig_t_a-pdlang:
	compiles $@ $^

# [line~]
pvan_line_t-hvcc pvan_line_t-libpd pvan_line_t-pdlang:
	compiles $@ $^
pvan_line_t_a-hvcc pvan_line_t_a-libpd pvan_line_t_a-pdlang:
	compiles $@ $^

# [vline~]
pvan_vline_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'vline~'"'"': pdlang does not lower it yet'
pvan_vline_t-libpd pvan_vline_t-pdlang:
	compiles $@ $^
pvan_vline_t_a-hvcc:
	refused $@ $^ '`vline~` (object 4): value computation is not modelled by the static loadbang schedule'
pvan_vline_t_a-libpd pvan_vline_t_a-pdlang:
	compiles $@ $^
pvan_vline_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'vline~'"'"': pdlang does not lower it yet'

# [snapshot~]
pvan_snapshot_t-hvcc pvan_snapshot_t-libpd pvan_snapshot_t-pdlang:
	compiles $@ $^
pvan_snapshot_t_a-hvcc pvan_snapshot_t_a-libpd pvan_snapshot_t_a-pdlang:
	compiles $@ $^

# [vsnapshot~]
pvan_vsnapshot_t-hvcc:
	refused $@ $^ '`vsnapshot~` (object 4): class `vsnapshot~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "vsnapshot~")'
pvan_vsnapshot_t-libpd pvan_vsnapshot_t-pdlang:
	compiles $@ $^
pvan_vsnapshot_t_a-hvcc:
	refused $@ $^ 'signal edge from `vsnapshot~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_vsnapshot_t_a-libpd pvan_vsnapshot_t_a-pdlang:
	compiles $@ $^
pvan_vsnapshot_t_q-hvcc:
	refused $@ $^ 'a signal -> control edge: `vsnapshot~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

# [env~]
pvan_env_t-hvcc pvan_env_t-libpd pvan_env_t-pdlang:
	compiles $@ $^
pvan_env_t_a-hvcc pvan_env_t_a-libpd pvan_env_t_a-pdlang:
	compiles $@ $^

# [threshold~]
pvan_threshold_t-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `threshold~` (object 4) inlet 1'
pvan_threshold_t-libpd pvan_threshold_t-pdlang:
	compiles $@ $^
pvan_threshold_t_a-hvcc pvan_threshold_t_a-libpd pvan_threshold_t_a-pdlang:
	compiles $@ $^

# [dac~]
pvan_dac_t-hvcc pvan_dac_t-libpd pvan_dac_t-pdlang:
	compiles $@ $^
pvan_dac_t_a-hvcc pvan_dac_t_a-libpd pvan_dac_t_a-pdlang:
	compiles $@ $^

# [adc~]
pvan_adc_t-hvcc:
	refused $@ $^ 'adc~ (object 4) has an incoming connection (from object 0, inlet 0): hvcc'"'"'s adc has no inlet'
pvan_adc_t-libpd pvan_adc_t-pdlang:
	refused $@ $^ 'adc~ (object 4) has an incoming connection (from object 0, inlet 0): pdlang does not lower a message into `adc~` (Pd'"'"'s `adc~` takes `set` to choose its input channels, src/d_dac.c `adc_set`)'
pvan_adc_t_a-hvcc pvan_adc_t_a-libpd pvan_adc_t_a-pdlang:
	compiles $@ $^

# [delwrite~]
pvan_delwrite_t-hvcc pvan_delwrite_t-libpd pvan_delwrite_t-pdlang:
	refused $@ $^ 'delwrite~ (object 4) has no table name: `delwrite~ <name> <ms>` is required'
pvan_delwrite_t_a-hvcc pvan_delwrite_t_a-libpd pvan_delwrite_t_a-pdlang:
	compiles $@ $^

# [delread~]
pvan_delread_t-hvcc pvan_delread_t-libpd pvan_delread_t-pdlang:
	refused $@ $^ 'delread~ (object 4) has no table name: `delread~ <name> <ms>` is required'
pvan_delread_t_a-hvcc pvan_delread_t_a-libpd pvan_delread_t_a-pdlang:
	compiles $@ $^

# [delread4~]
pvan_delread4_t-hvcc pvan_delread4_t-libpd pvan_delread4_t-pdlang:
	refused $@ $^ 'delread4~ (object 4) has no table name: `delread4~ <name>` is required'
pvan_delread4_t_a-hvcc pvan_delread4_t_a-libpd pvan_delread4_t_a-pdlang:
	compiles $@ $^

# [vd~]
pvan_vd_t-hvcc pvan_vd_t-libpd pvan_vd_t-pdlang:
	refused $@ $^ 'vd~ (object 4) has no table name: `vd~ <name>` is required'
pvan_vd_t_a-hvcc pvan_vd_t_a-libpd pvan_vd_t_a-pdlang:
	compiles $@ $^

# [fft~]
pvan_fft_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fft~'"'"': pdlang does not lower it yet'
pvan_fft_t-libpd pvan_fft_t-pdlang:
	compiles $@ $^
pvan_fft_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fft~'"'"': pdlang does not lower it yet'
pvan_fft_t_a-libpd pvan_fft_t_a-pdlang:
	compiles $@ $^
pvan_fft_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'fft~'"'"': pdlang does not lower it yet'

# [ifft~]
pvan_ifft_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'ifft~'"'"': pdlang does not lower it yet'
pvan_ifft_t-libpd pvan_ifft_t-pdlang:
	compiles $@ $^
pvan_ifft_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'ifft~'"'"': pdlang does not lower it yet'
pvan_ifft_t_a-libpd pvan_ifft_t_a-pdlang:
	compiles $@ $^
pvan_ifft_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'ifft~'"'"': pdlang does not lower it yet'

# [rfft~]
pvan_rfft_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rfft~'"'"': pdlang does not lower it yet'
pvan_rfft_t-libpd pvan_rfft_t-pdlang:
	compiles $@ $^
pvan_rfft_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rfft~'"'"': pdlang does not lower it yet'
pvan_rfft_t_a-libpd pvan_rfft_t_a-pdlang:
	compiles $@ $^
pvan_rfft_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rfft~'"'"': pdlang does not lower it yet'

# [rifft~]
pvan_rifft_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rifft~'"'"': pdlang does not lower it yet'
pvan_rifft_t-libpd pvan_rifft_t-pdlang:
	compiles $@ $^
pvan_rifft_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rifft~'"'"': pdlang does not lower it yet'
pvan_rifft_t_a-libpd pvan_rifft_t_a-pdlang:
	compiles $@ $^
pvan_rifft_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'rifft~'"'"': pdlang does not lower it yet'

# [framp~]
pvan_framp_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'framp~'"'"': pdlang does not lower it yet'
pvan_framp_t-libpd pvan_framp_t-pdlang:
	compiles $@ $^
pvan_framp_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'framp~'"'"': pdlang does not lower it yet'
pvan_framp_t_a-libpd pvan_framp_t_a-pdlang:
	compiles $@ $^
pvan_framp_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'framp~'"'"': pdlang does not lower it yet'

# [hip~]
pvan_hip_t-hvcc pvan_hip_t-libpd pvan_hip_t-pdlang:
	compiles $@ $^
pvan_hip_t_a-hvcc pvan_hip_t_a-libpd pvan_hip_t_a-pdlang:
	compiles $@ $^

# [lop~]
pvan_lop_t-hvcc:
	refused $@ $^ 'lop~ (object 4) inlet 1 is connected (from object 1); runtime cutoff changes (control inlet 1) are out of the signal-graph scope'
pvan_lop_t-libpd pvan_lop_t-pdlang:
	compiles $@ $^
pvan_lop_t_a-hvcc:
	refused $@ $^ 'lop~ (object 4) inlet 1 is connected (from object 0); runtime cutoff changes (control inlet 1) are out of the signal-graph scope'
pvan_lop_t_a-libpd pvan_lop_t_a-pdlang:
	compiles $@ $^
pvan_lop_t_q-hvcc:
	refused $@ $^ 'lop~ (object 4) inlet 1 is connected (from object 0); runtime cutoff changes (control inlet 1) are out of the signal-graph scope'

# [bp~]
pvan_bp_t-hvcc pvan_bp_t-libpd pvan_bp_t-pdlang:
	refused $@ $^ 'bp~ (object 4) inlet 1 is connected (from object 0); runtime fc/q changes (control inlets 1, 2) are out of the signal-graph scope'
pvan_bp_t_a-hvcc pvan_bp_t_a-libpd pvan_bp_t_a-pdlang:
	compiles $@ $^

# [biquad~]
pvan_biquad_t-hvcc pvan_biquad_t-libpd pvan_biquad_t-pdlang:
	compiles $@ $^
pvan_biquad_t_a-hvcc pvan_biquad_t_a-libpd pvan_biquad_t_a-pdlang:
	compiles $@ $^

# [samphold~]
pvan_samphold_t-hvcc pvan_samphold_t-libpd pvan_samphold_t-pdlang:
	compiles $@ $^
pvan_samphold_t_a-hvcc pvan_samphold_t_a-libpd pvan_samphold_t_a-pdlang:
	compiles $@ $^

# [rpole~]
pvan_rpole_t-hvcc pvan_rpole_t-libpd pvan_rpole_t-pdlang:
	compiles $@ $^
pvan_rpole_t_a-hvcc pvan_rpole_t_a-libpd pvan_rpole_t_a-pdlang:
	compiles $@ $^

# [rzero~]
pvan_rzero_t-hvcc pvan_rzero_t-libpd pvan_rzero_t-pdlang:
	compiles $@ $^
pvan_rzero_t_a-hvcc pvan_rzero_t_a-libpd pvan_rzero_t_a-pdlang:
	compiles $@ $^

# [rzero_rev~]
pvan_rzerox5frev_t-hvcc pvan_rzerox5frev_t-libpd pvan_rzerox5frev_t-pdlang:
	compiles $@ $^
pvan_rzerox5frev_t_a-hvcc pvan_rzerox5frev_t_a-libpd pvan_rzerox5frev_t_a-pdlang:
	compiles $@ $^

# [cpole~]
pvan_cpole_t-hvcc pvan_cpole_t-libpd pvan_cpole_t-pdlang:
	compiles $@ $^
pvan_cpole_t_a-hvcc pvan_cpole_t_a-libpd pvan_cpole_t_a-pdlang:
	compiles $@ $^

# [czero~]
pvan_czero_t-hvcc pvan_czero_t-libpd pvan_czero_t-pdlang:
	compiles $@ $^
pvan_czero_t_a-hvcc pvan_czero_t_a-libpd pvan_czero_t_a-pdlang:
	compiles $@ $^

# [czero_rev~]
pvan_czerox5frev_t-hvcc pvan_czerox5frev_t-libpd pvan_czerox5frev_t-pdlang:
	compiles $@ $^
pvan_czerox5frev_t_a-hvcc pvan_czerox5frev_t_a-libpd pvan_czerox5frev_t_a-pdlang:
	compiles $@ $^

# [slop~]
pvan_slop_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'slop~'"'"': pdlang does not lower it yet'
pvan_slop_t-libpd pvan_slop_t-pdlang:
	compiles $@ $^
pvan_slop_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'slop~'"'"': pdlang does not lower it yet'
pvan_slop_t_a-libpd pvan_slop_t_a-pdlang:
	compiles $@ $^
pvan_slop_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'slop~'"'"': pdlang does not lower it yet'

# [send~]
pvan_send_t-hvcc pvan_send_t-libpd pvan_send_t-pdlang:
	refused $@ $^ 'send~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_send_t_a-hvcc pvan_send_t_a-libpd pvan_send_t_a-pdlang:
	compiles $@ $^

# [s~]
pvan_s_t-hvcc pvan_s_t-libpd pvan_s_t-pdlang:
	refused $@ $^ 's~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_s_t_a-hvcc pvan_s_t_a-libpd pvan_s_t_a-pdlang:
	compiles $@ $^

# [receive~]
pvan_receive_t-hvcc pvan_receive_t-libpd pvan_receive_t-pdlang:
	refused $@ $^ 'receive~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_receive_t_a-hvcc pvan_receive_t_a-libpd pvan_receive_t_a-pdlang:
	compiles $@ $^

# [r~]
pvan_r_t-hvcc pvan_r_t-libpd pvan_r_t-pdlang:
	refused $@ $^ 'r~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_r_t_a-hvcc pvan_r_t_a-libpd pvan_r_t_a-pdlang:
	compiles $@ $^

# [catch~]
pvan_catch_t-hvcc pvan_catch_t-libpd pvan_catch_t-pdlang:
	refused $@ $^ 'catch~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_catch_t_a-hvcc pvan_catch_t_a-libpd pvan_catch_t_a-pdlang:
	compiles $@ $^

# [throw~]
pvan_throw_t-hvcc pvan_throw_t-libpd pvan_throw_t-pdlang:
	refused $@ $^ 'throw~ (object 4) has no name: an unnamed signal send/receive is not supported'
pvan_throw_t_a-hvcc pvan_throw_t_a-libpd pvan_throw_t_a-pdlang:
	compiles $@ $^

# [dbtorms~]
pvan_dbtorms_t-hvcc pvan_dbtorms_t-libpd pvan_dbtorms_t-pdlang:
	compiles $@ $^
pvan_dbtorms_t_a-hvcc pvan_dbtorms_t_a-libpd pvan_dbtorms_t_a-pdlang:
	compiles $@ $^

# [rmstodb~]
pvan_rmstodb_t-hvcc pvan_rmstodb_t-libpd pvan_rmstodb_t-pdlang:
	compiles $@ $^
pvan_rmstodb_t_a-hvcc pvan_rmstodb_t_a-libpd pvan_rmstodb_t_a-pdlang:
	compiles $@ $^

# [dbtopow~]
pvan_dbtopow_t-hvcc pvan_dbtopow_t-libpd pvan_dbtopow_t-pdlang:
	compiles $@ $^
pvan_dbtopow_t_a-hvcc pvan_dbtopow_t_a-libpd pvan_dbtopow_t_a-pdlang:
	compiles $@ $^

# [powtodb~]
pvan_powtodb_t-hvcc pvan_powtodb_t-libpd pvan_powtodb_t-pdlang:
	compiles $@ $^
pvan_powtodb_t_a-hvcc pvan_powtodb_t_a-libpd pvan_powtodb_t_a-pdlang:
	compiles $@ $^

# [mtof~]
pvan_mtof_t-hvcc pvan_mtof_t-libpd pvan_mtof_t-pdlang:
	compiles $@ $^
pvan_mtof_t_a-hvcc pvan_mtof_t_a-libpd pvan_mtof_t_a-pdlang:
	compiles $@ $^

# [ftom~]
pvan_ftom_t-hvcc pvan_ftom_t-libpd pvan_ftom_t-pdlang:
	compiles $@ $^
pvan_ftom_t_a-hvcc pvan_ftom_t_a-libpd pvan_ftom_t_a-pdlang:
	compiles $@ $^

# [rsqrt~]
pvan_rsqrt_t-hvcc pvan_rsqrt_t-libpd pvan_rsqrt_t-pdlang:
	compiles $@ $^
pvan_rsqrt_t_a-hvcc pvan_rsqrt_t_a-libpd pvan_rsqrt_t_a-pdlang:
	compiles $@ $^

# [q8_rsqrt~]
pvan_q8x5frsqrt_t-hvcc pvan_q8x5frsqrt_t-libpd pvan_q8x5frsqrt_t-pdlang:
	compiles $@ $^
pvan_q8x5frsqrt_t_a-hvcc pvan_q8x5frsqrt_t_a-libpd pvan_q8x5frsqrt_t_a-pdlang:
	compiles $@ $^

# [sqrt~]
pvan_sqrt_t-hvcc pvan_sqrt_t-libpd pvan_sqrt_t-pdlang:
	compiles $@ $^
pvan_sqrt_t_a-hvcc pvan_sqrt_t_a-libpd pvan_sqrt_t_a-pdlang:
	compiles $@ $^

# [q8_sqrt~]
pvan_q8x5fsqrt_t-hvcc pvan_q8x5fsqrt_t-libpd pvan_q8x5fsqrt_t-pdlang:
	compiles $@ $^
pvan_q8x5fsqrt_t_a-hvcc pvan_q8x5fsqrt_t_a-libpd pvan_q8x5fsqrt_t_a-pdlang:
	compiles $@ $^

# [wrap~]
pvan_wrap_t-hvcc pvan_wrap_t-libpd pvan_wrap_t-pdlang:
	compiles $@ $^
pvan_wrap_t_a-hvcc pvan_wrap_t_a-libpd pvan_wrap_t_a-pdlang:
	compiles $@ $^

# [exp~]
pvan_exp_t-hvcc pvan_exp_t-libpd pvan_exp_t-pdlang:
	compiles $@ $^
pvan_exp_t_a-hvcc pvan_exp_t_a-libpd pvan_exp_t_a-pdlang:
	compiles $@ $^

# [abs~]
pvan_abs_t-hvcc pvan_abs_t-libpd pvan_abs_t-pdlang:
	compiles $@ $^
pvan_abs_t_a-hvcc pvan_abs_t_a-libpd pvan_abs_t_a-pdlang:
	compiles $@ $^

# [clip~]
pvan_clip_t-hvcc pvan_clip_t-libpd pvan_clip_t-pdlang:
	compiles $@ $^
pvan_clip_t_a-hvcc pvan_clip_t_a-libpd pvan_clip_t_a-pdlang:
	compiles $@ $^

# [print~]
pvan_print_t-hvcc:
	refused $@ $^ '`print~` (object 4): class `print~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "print~")'
pvan_print_t-libpd pvan_print_t-pdlang:
	compiles $@ $^
pvan_print_t_a-hvcc:
	refused $@ $^ '`print~` (object 4): class `print~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "print~")'
pvan_print_t_a-libpd pvan_print_t_a-pdlang:
	compiles $@ $^
pvan_print_t_q-hvcc:
	refused $@ $^ '`print~` (object 4): class `print~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "print~")'

# [bang~]
pvan_bang_t-hvcc:
	compiles $@ $^
pvan_bang_t-libpd pvan_bang_t-pdlang:
	refused $@ $^ '`bang~` (object 4): a message into this signal object (a `set` or a float into a signal table reader, say) is not lowered in a patch the run-time queue lowers in libpd / pdlang mode (from object 0 into inlet 0)'
pvan_bang_t_a-hvcc pvan_bang_t_a-libpd pvan_bang_t_a-pdlang:
	compiles $@ $^

# [snake_in~]
pvan_snakex5fin_t-hvcc pvan_snakex5fin_t-libpd pvan_snakex5fin_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_in~'"'"': pdlang does not lower it yet'
pvan_snakex5fin_t_a-hvcc pvan_snakex5fin_t_a-libpd pvan_snakex5fin_t_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_in~'"'"': pdlang does not lower it yet'
pvan_snakex5fin_t_q-hvcc pvan_snakex5fin_t_q-libpd pvan_snakex5fin_t_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_in~'"'"': pdlang does not lower it yet'

# [snake_out~]
pvan_snakex5fout_t-hvcc pvan_snakex5fout_t-libpd pvan_snakex5fout_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_out~'"'"': pdlang does not lower it yet'
pvan_snakex5fout_t_a-hvcc pvan_snakex5fout_t_a-libpd pvan_snakex5fout_t_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_out~'"'"': pdlang does not lower it yet'
pvan_snakex5fout_t_q-hvcc pvan_snakex5fout_t_q-libpd pvan_snakex5fout_t_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake_out~'"'"': pdlang does not lower it yet'

# [snake~]
pvan_snake_t-hvcc pvan_snake_t-libpd pvan_snake_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_a-hvcc pvan_snake_t_a-libpd pvan_snake_t_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_q-hvcc pvan_snake_t_q-libpd pvan_snake_t_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'

# [phasor~]
pvan_phasor_t-hvcc pvan_phasor_t-libpd pvan_phasor_t-pdlang:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `phasor~` (object 4) inlet 1'
pvan_phasor_t_a-hvcc pvan_phasor_t_a-libpd pvan_phasor_t_a-pdlang:
	compiles $@ $^

# [cos~]
pvan_cos_t-hvcc pvan_cos_t-libpd pvan_cos_t-pdlang:
	compiles $@ $^
pvan_cos_t_a-hvcc pvan_cos_t_a-libpd pvan_cos_t_a-pdlang:
	compiles $@ $^

# [osc~]
pvan_osc_t-hvcc:
	refused $@ $^ 'osc~ (object 4) inlet 1 is connected (from object 0): only a constant osc~ <f> or loadbang-schedule messages into its frequency / phase inlets are supported (a signal-rate osc~ input is not)'
pvan_osc_t-libpd pvan_osc_t-pdlang:
	compiles $@ $^
pvan_osc_t_a-hvcc pvan_osc_t_a-libpd pvan_osc_t_a-pdlang:
	compiles $@ $^

# [vcf~]
pvan_vcf_t-hvcc pvan_vcf_t-libpd pvan_vcf_t-pdlang:
	compiles $@ $^
pvan_vcf_t_a-hvcc pvan_vcf_t_a-libpd pvan_vcf_t_a-pdlang:
	compiles $@ $^

# [noise~]
pvan_noise_t-hvcc pvan_noise_t-libpd pvan_noise_t-pdlang:
	refused $@ $^ 'noise~ (object 4) inlet 0 is connected (from object 0); the "set state" control inlet is out of the signal-graph scope'
pvan_noise_t_a-hvcc pvan_noise_t_a-libpd pvan_noise_t_a-pdlang:
	compiles $@ $^

# [tabosc4~]
pvan_tabosc4_t-hvcc:
	refused $@ $^ '`tabosc4~` (object 4): pdlang lowers `tabosc4~` in hvcc mode only as libs/pd/tabosc4~.pd builds it, over a patch table of at least 2 points that nothing writes or that one top-level `tabwrite~` writes, with no `set` into it: it names no table (hvcc'"'"'s `$$1`, a required argument)'
pvan_tabosc4_t-libpd pvan_tabosc4_t-pdlang:
	refused $@ $^ '`tabosc4~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `tabwrite~` after its readers: it names no table (Pd outputs zeros and reports no such array)'
pvan_tabosc4_t_a-hvcc pvan_tabosc4_t_a-libpd pvan_tabosc4_t_a-pdlang:
	compiles $@ $^

# [soundfiler]
pvan_soundfiler-hvcc:
	refused $@ $^ '`soundfiler` (object 4): class `soundfiler` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "soundfiler")'
pvan_soundfiler-libpd pvan_soundfiler-pdlang:
	refused $@ $^ '`soundfiler` (object 4): class `soundfiler` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_soundfiler_a-hvcc:
	refused $@ $^ '`soundfiler` (object 4): is not a supported control target'
pvan_soundfiler_a-libpd pvan_soundfiler_a-pdlang:
	refused $@ $^ '`soundfiler` (object 4): `soundfiler` has no method for `bang` (Pd: "no method"; only `read` is built)'
pvan_soundfiler_q-hvcc:
	refused $@ $^ '`soundfiler` (object 4): is not lowered by the run-time control queue'
pvan_soundfiler_q-libpd pvan_soundfiler_q-pdlang:
	refused $@ $^ '`soundfiler` (object 4): `soundfiler` has no method for `bang` (Pd: "no method"; only `read` is built)'

# [readsf~]
pvan_readsf_t-hvcc pvan_readsf_t-libpd pvan_readsf_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'readsf~'"'"': pdlang does not lower it yet'
pvan_readsf_t_a-hvcc pvan_readsf_t_a-libpd pvan_readsf_t_a-pdlang:
	refused $@ $^ 'signal edge from `readsf~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_readsf_t_q-hvcc pvan_readsf_t_q-libpd pvan_readsf_t_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `readsf~` (object 4) outlet 1 -> `print` (object 5) inlet 0'

# [writesf~]
pvan_writesf_t-hvcc:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "writesf~")'
pvan_writesf_t-libpd pvan_writesf_t-pdlang:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_writesf_t_a-hvcc:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "writesf~")'
pvan_writesf_t_a-libpd pvan_writesf_t_a-pdlang:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_writesf_t_q-hvcc:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "writesf~")'
pvan_writesf_t_q-libpd pvan_writesf_t_q-pdlang:
	refused $@ $^ '`writesf~` (object 4): class `writesf~` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'

# [block~]
pvan_block_t-hvcc:
	refused $@ $^ '`block~` (object 4): class `block~` is not lowered by pdlang except as an unconnected box (output-neutral in hvcc)'
pvan_block_t-libpd pvan_block_t-pdlang:
	refused $@ $^ '`block~` (object 4): class `block~` is not lowered by pdlang except as an unconnected box'
pvan_block_t_a-hvcc pvan_block_t_a-libpd pvan_block_t_a-pdlang:
	compiles $@ $^

# [switch~]
pvan_switch_t-hvcc:
	refused $@ $^ '`switch~` (object 4): class `switch~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "switch~")'
pvan_switch_t-libpd pvan_switch_t-pdlang:
	compiles $@ $^
pvan_switch_t_a-hvcc:
	refused $@ $^ '`switch~` (object 4): an unconnected, unnamed `switch~` box has no effect without input: dropped [-Werror,-Wdropped-box]'
pvan_switch_t_a-libpd pvan_switch_t_a-pdlang:
	compiles $@ $^
pvan_switch_t_q-hvcc:
	refused $@ $^ '`switch~` (object 4): an unconnected, unnamed `switch~` box has no effect without input: dropped [-Werror,-Wdropped-box]'

# [samplerate~]
pvan_samplerate_t-hvcc:
	compiles $@ $^
pvan_samplerate_t-libpd pvan_samplerate_t-pdlang:
	refused $@ $^ '`samplerate~` (object 4): takes a bang only: a float, symbol or list message into it (Pd posts an error) is not lowered'
pvan_samplerate_t_a-hvcc pvan_samplerate_t_a-libpd pvan_samplerate_t_a-pdlang:
	compiles $@ $^

# [libpd_receive]
pvan_libpdx5freceive-hvcc:
	refused $@ $^ '`libpd_receive` (object 4): class `libpd_receive` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "libpd_receive")'
pvan_libpdx5freceive-libpd pvan_libpdx5freceive-pdlang:
	refused $@ $^ '`libpd_receive` (object 4): class `libpd_receive` is not lowered by pdlang: it is libpd'"'"'s own receive hook, not a Pd object, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_libpdx5freceive_a-hvcc pvan_libpdx5freceive_a-libpd pvan_libpdx5freceive_a-pdlang:
	refused $@ $^ '`libpd_receive` (object 4): is not a supported control target'
pvan_libpdx5freceive_q-hvcc pvan_libpdx5freceive_q-libpd pvan_libpdx5freceive_q-pdlang:
	refused $@ $^ '`libpd_receive` (object 4): is not lowered by the run-time control queue'

# [bob~]
pvan_bob_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'bob~'"'"': pdlang does not lower it yet'
pvan_bob_t-libpd pvan_bob_t-pdlang:
	compiles $@ $^
pvan_bob_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'bob~'"'"': pdlang does not lower it yet'
pvan_bob_t_a-libpd pvan_bob_t_a-pdlang:
	compiles $@ $^
pvan_bob_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'bob~'"'"': pdlang does not lower it yet'

# [bonk~]
pvan_bonk_t-hvcc:
	refused $@ $^ '`bonk~` (object 4): class `bonk~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "bonk~")'
pvan_bonk_t-libpd pvan_bonk_t-pdlang:
	refused $@ $^ '`bonk~` (object 4): class `bonk~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_bonk_t_a-hvcc pvan_bonk_t_a-libpd pvan_bonk_t_a-pdlang:
	refused $@ $^ 'signal edge from `bonk~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_bonk_t_q-hvcc pvan_bonk_t_q-libpd pvan_bonk_t_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `bonk~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

# [choice]
pvan_choice-hvcc:
	refused $@ $^ '`choice` (object 4): class `choice` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "choice")'
pvan_choice-libpd pvan_choice-pdlang:
	compiles $@ $^
pvan_choice_a-hvcc:
	refused $@ $^ '`choice` (object 4): is not a supported control target'
pvan_choice_a-libpd pvan_choice_a-pdlang:
	compiles $@ $^
pvan_choice_q-hvcc:
	refused $@ $^ '`choice` (object 4): is not lowered by the run-time control queue'

# [fiddle~]
pvan_fiddle_t-hvcc:
	refused $@ $^ '`fiddle~` (object 4): class `fiddle~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fiddle~")'
pvan_fiddle_t-libpd pvan_fiddle_t-pdlang:
	refused $@ $^ '`fiddle~` (object 4): class `fiddle~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_fiddle_t_a-hvcc pvan_fiddle_t_a-libpd pvan_fiddle_t_a-pdlang:
	refused $@ $^ 'signal edge from `fiddle~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_fiddle_t_q-hvcc pvan_fiddle_t_q-libpd pvan_fiddle_t_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `fiddle~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

# [fiddle]
pvan_fiddle-hvcc:
	refused $@ $^ '`fiddle` (object 4): class `fiddle` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fiddle")'
pvan_fiddle-libpd pvan_fiddle-pdlang:
	refused $@ $^ '`fiddle` (object 4): class `fiddle` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_fiddle_a-hvcc:
	refused $@ $^ '`fiddle` (object 4): class `fiddle` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "fiddle")'
pvan_fiddle_a-libpd pvan_fiddle_a-pdlang:
	refused $@ $^ '`fiddle` (object 4): class `fiddle` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_fiddle_q-hvcc pvan_fiddle_q-libpd pvan_fiddle_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `sig~` (object 0) outlet 0 -> `fiddle` (object 4) inlet 0'

# [loop~]
pvan_loop_t-hvcc pvan_loop_t-libpd pvan_loop_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'loop~'"'"': pdlang does not lower it yet'
pvan_loop_t_a-hvcc pvan_loop_t_a-libpd pvan_loop_t_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'loop~'"'"': pdlang does not lower it yet'
pvan_loop_t_q-hvcc pvan_loop_t_q-libpd pvan_loop_t_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'loop~'"'"': pdlang does not lower it yet'

# [lrshift~]
pvan_lrshift_t-hvcc:
	refused $@ $^ 'unsupported object class '"'"'lrshift~'"'"': pdlang does not lower it yet'
pvan_lrshift_t-libpd pvan_lrshift_t-pdlang:
	compiles $@ $^
pvan_lrshift_t_a-hvcc:
	refused $@ $^ 'unsupported object class '"'"'lrshift~'"'"': pdlang does not lower it yet'
pvan_lrshift_t_a-libpd pvan_lrshift_t_a-pdlang:
	compiles $@ $^
pvan_lrshift_t_q-hvcc:
	refused $@ $^ 'unsupported object class '"'"'lrshift~'"'"': pdlang does not lower it yet'

# [pd~]
pvan_pd_t-hvcc pvan_pd_t-libpd pvan_pd_t-pdlang:
	refused $@ $^ 'unsupported object class '"'"'pd~'"'"': pdlang does not lower it yet'
pvan_pd_t_a-hvcc pvan_pd_t_a-libpd pvan_pd_t_a-pdlang:
	refused $@ $^ 'signal edge from `pd~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_pd_t_q-hvcc pvan_pd_t_q-libpd pvan_pd_t_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `pd~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

# [pique]
pvan_pique-hvcc:
	refused $@ $^ '`pique` (object 4): class `pique` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "pique")'
pvan_pique-libpd pvan_pique-pdlang:
	refused $@ $^ '`pique` (object 4): class `pique` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_pique_a-hvcc pvan_pique_a-libpd pvan_pique_a-pdlang:
	refused $@ $^ '`pique` (object 4): is not a supported control target'
pvan_pique_q-hvcc pvan_pique_q-libpd pvan_pique_q-pdlang:
	refused $@ $^ '`pique` (object 4): is not lowered by the run-time control queue'

# [sigmund~]
pvan_sigmund_t-hvcc:
	refused $@ $^ '`sigmund~` (object 4): class `sigmund~` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "sigmund~")'
pvan_sigmund_t-libpd pvan_sigmund_t-pdlang:
	refused $@ $^ '`sigmund~` (object 4): class `sigmund~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_sigmund_t_a-hvcc pvan_sigmund_t_a-libpd pvan_sigmund_t_a-pdlang:
	refused $@ $^ 'signal edge from `sigmund~` (node 4) into the control object `print` (node 5) inlet 0: control that reads a signal is outside the static loadbang schedule'
pvan_sigmund_t_q-hvcc pvan_sigmund_t_q-libpd pvan_sigmund_t_q-pdlang:
	refused $@ $^ 'a signal -> control edge: `sigmund~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

# [stdout]
pvan_stdout-hvcc:
	refused $@ $^ '`stdout` (object 4): class `stdout` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "stdout")'
pvan_stdout-libpd pvan_stdout-pdlang:
	refused $@ $^ '`stdout` (object 4): class `stdout` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")'
pvan_stdout_a-hvcc pvan_stdout_a-libpd pvan_stdout_a-pdlang:
	refused $@ $^ '`stdout` (object 4): is not a supported control target'
pvan_stdout_q-hvcc pvan_stdout_q-libpd pvan_stdout_q-pdlang:
	refused $@ $^ '`stdout` (object 4): is not lowered by the run-time control queue'

# [bang]
pvan_bang-hvcc pvan_bang-libpd pvan_bang-pdlang:
	compiles $@ $^
pvan_bang_a-hvcc pvan_bang_a-libpd pvan_bang_a-pdlang:
	compiles $@ $^

# [float]
pvan_float-hvcc pvan_float-libpd pvan_float-pdlang:
	compiles $@ $^
pvan_float_a-hvcc pvan_float_a-libpd pvan_float_a-pdlang:
	compiles $@ $^

# [symbol]
pvan_symbol-hvcc pvan_symbol-libpd pvan_symbol-pdlang:
	compiles $@ $^
pvan_symbol_a-hvcc pvan_symbol_a-libpd pvan_symbol_a-pdlang:
	compiles $@ $^

# [list]
pvan_list-hvcc pvan_list-libpd pvan_list-pdlang:
	compiles $@ $^
pvan_list_a-hvcc pvan_list_a-libpd pvan_list_a-pdlang:
	compiles $@ $^

# [array define]
pvan_array_define-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_define-libpd pvan_array_define-pdlang:
	refused $@ $^ '`array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode'
pvan_array_define_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_define_a-libpd pvan_array_define_a-pdlang:
	refused $@ $^ '`array` (object 4): a connection from `array define`'"'"'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode'
pvan_array_define_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'
pvan_array_define_q-libpd pvan_array_define_q-pdlang:
	refused $@ $^ '`array` (object 4): a connection from `array define`'"'"'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode'

# [array d]
pvan_array_d-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_d-libpd pvan_array_d-pdlang:
	refused $@ $^ '`array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode'
pvan_array_d_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_d_a-libpd pvan_array_d_a-pdlang:
	refused $@ $^ '`array` (object 4): a connection from `array define`'"'"'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode'
pvan_array_d_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'
pvan_array_d_q-libpd pvan_array_d_q-pdlang:
	refused $@ $^ '`array` (object 4): a connection from `array define`'"'"'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode'

# [array size]
pvan_array_size-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_size-libpd pvan_array_size-pdlang:
	refused $@ $^ '`array` (object 4): `array size` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_size_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_size_a-libpd pvan_array_size_a-pdlang:
	compiles $@ $^
pvan_array_size_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array sum]
pvan_array_sum-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_sum-libpd pvan_array_sum-pdlang:
	refused $@ $^ '`array` (object 4): `array sum` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_sum_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_sum_a-libpd pvan_array_sum_a-pdlang:
	compiles $@ $^
pvan_array_sum_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array get]
pvan_array_get-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_get-libpd pvan_array_get-pdlang:
	refused $@ $^ '`array` (object 4): `array get` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_get_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_get_a-libpd pvan_array_get_a-pdlang:
	compiles $@ $^
pvan_array_get_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array set]
pvan_array_set-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_set-libpd pvan_array_set-pdlang:
	refused $@ $^ '`array` (object 4): `array set` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_set_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_set_a-libpd pvan_array_set_a-pdlang:
	compiles $@ $^
pvan_array_set_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array quantile]
pvan_array_quantile-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_quantile-libpd pvan_array_quantile-pdlang:
	refused $@ $^ '`array` (object 4): `array quantile` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_quantile_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_quantile_a-libpd pvan_array_quantile_a-pdlang:
	compiles $@ $^
pvan_array_quantile_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array random]
pvan_array_random-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_random-libpd pvan_array_random-pdlang:
	refused $@ $^ '`array` (object 4): `array random` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_random_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_random_a-libpd pvan_array_random_a-pdlang:
	compiles $@ $^
pvan_array_random_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array max]
pvan_array_max-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_max-libpd pvan_array_max-pdlang:
	refused $@ $^ '`array` (object 4): `array max` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_max_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_max_a-libpd pvan_array_max_a-pdlang:
	compiles $@ $^
pvan_array_max_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [array min]
pvan_array_min-hvcc:
	refused $@ $^ '`array` (object 4): class `array` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "array")'
pvan_array_min-libpd pvan_array_min-pdlang:
	refused $@ $^ '`array` (object 4): `array min` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'
pvan_array_min_a-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule'
pvan_array_min_a-libpd pvan_array_min_a-pdlang:
	compiles $@ $^
pvan_array_min_q-hvcc:
	refused $@ $^ '`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue'

# [file define]
pvan_file_define-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_define-libpd pvan_file_define-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_define_a-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_define_a-libpd pvan_file_define_a-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_define_q-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_define_q-libpd pvan_file_define_q-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'

# [file handle]
pvan_file_handle-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_handle-libpd pvan_file_handle-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_handle_a-hvcc pvan_file_handle_a-libpd pvan_file_handle_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_handle_q-hvcc pvan_file_handle_q-libpd pvan_file_handle_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file which]
pvan_file_which-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_which-libpd pvan_file_which-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_which_a-hvcc pvan_file_which_a-libpd pvan_file_which_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_which_q-hvcc pvan_file_which_q-libpd pvan_file_which_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file patchpath]
pvan_file_patchpath-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_patchpath-libpd pvan_file_patchpath-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_patchpath_a-hvcc pvan_file_patchpath_a-libpd pvan_file_patchpath_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_patchpath_q-hvcc pvan_file_patchpath_q-libpd pvan_file_patchpath_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file glob]
pvan_file_glob-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_glob-libpd pvan_file_glob-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_glob_a-hvcc pvan_file_glob_a-libpd pvan_file_glob_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_glob_q-hvcc pvan_file_glob_q-libpd pvan_file_glob_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file stat]
pvan_file_stat-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_stat-libpd pvan_file_stat-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_stat_a-hvcc pvan_file_stat_a-libpd pvan_file_stat_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_stat_q-hvcc pvan_file_stat_q-libpd pvan_file_stat_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file size]
pvan_file_size-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_size-libpd pvan_file_size-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_size_a-hvcc pvan_file_size_a-libpd pvan_file_size_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_size_q-hvcc pvan_file_size_q-libpd pvan_file_size_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file isfile]
pvan_file_isfile-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_isfile-libpd pvan_file_isfile-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_isfile_a-hvcc pvan_file_isfile_a-libpd pvan_file_isfile_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_isfile_q-hvcc pvan_file_isfile_q-libpd pvan_file_isfile_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file isdirectory]
pvan_file_isdirectory-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_isdirectory-libpd pvan_file_isdirectory-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_isdirectory_a-hvcc pvan_file_isdirectory_a-libpd pvan_file_isdirectory_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_isdirectory_q-hvcc pvan_file_isdirectory_q-libpd pvan_file_isdirectory_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file mkdir]
pvan_file_mkdir-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_mkdir-libpd pvan_file_mkdir-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_mkdir_a-hvcc pvan_file_mkdir_a-libpd pvan_file_mkdir_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_mkdir_q-hvcc pvan_file_mkdir_q-libpd pvan_file_mkdir_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file delete]
pvan_file_delete-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_delete-libpd pvan_file_delete-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_delete_a-hvcc pvan_file_delete_a-libpd pvan_file_delete_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_delete_q-hvcc pvan_file_delete_q-libpd pvan_file_delete_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file copy]
pvan_file_copy-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_copy-libpd pvan_file_copy-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_copy_a-hvcc pvan_file_copy_a-libpd pvan_file_copy_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_copy_q-hvcc pvan_file_copy_q-libpd pvan_file_copy_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file move]
pvan_file_move-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_move-libpd pvan_file_move-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_move_a-hvcc pvan_file_move_a-libpd pvan_file_move_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_move_q-hvcc pvan_file_move_q-libpd pvan_file_move_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file cwd]
pvan_file_cwd-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_cwd-libpd pvan_file_cwd-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_cwd_a-hvcc pvan_file_cwd_a-libpd pvan_file_cwd_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_cwd_q-hvcc pvan_file_cwd_q-libpd pvan_file_cwd_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file split]
pvan_file_split-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_split-libpd pvan_file_split-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_split_a-hvcc pvan_file_split_a-libpd pvan_file_split_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_split_q-hvcc pvan_file_split_q-libpd pvan_file_split_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file join]
pvan_file_join-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_join-libpd pvan_file_join-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_join_a-hvcc pvan_file_join_a-libpd pvan_file_join_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_join_q-hvcc pvan_file_join_q-libpd pvan_file_join_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file splitext]
pvan_file_splitext-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_splitext-libpd pvan_file_splitext-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_splitext_a-hvcc pvan_file_splitext_a-libpd pvan_file_splitext_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_splitext_q-hvcc pvan_file_splitext_q-libpd pvan_file_splitext_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file splitname]
pvan_file_splitname-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_splitname-libpd pvan_file_splitname-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_splitname_a-hvcc pvan_file_splitname_a-libpd pvan_file_splitname_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_splitname_q-hvcc pvan_file_splitname_q-libpd pvan_file_splitname_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file isabsolute]
pvan_file_isabsolute-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_isabsolute-libpd pvan_file_isabsolute-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_isabsolute_a-hvcc pvan_file_isabsolute_a-libpd pvan_file_isabsolute_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_isabsolute_q-hvcc pvan_file_isabsolute_q-libpd pvan_file_isabsolute_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [file normalize]
pvan_file_normalize-hvcc:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "file")'
pvan_file_normalize-libpd pvan_file_normalize-pdlang:
	refused $@ $^ '`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_file_normalize_a-hvcc pvan_file_normalize_a-libpd pvan_file_normalize_a-pdlang:
	refused $@ $^ '`file` (object 4): is not a supported control target'
pvan_file_normalize_q-hvcc pvan_file_normalize_q-libpd pvan_file_normalize_q-pdlang:
	refused $@ $^ '`file` (object 4): is not lowered by the run-time control queue'

# [list append]
pvan_list_append-hvcc pvan_list_append-libpd pvan_list_append-pdlang:
	compiles $@ $^
pvan_list_append_a-hvcc:
	refused $@ $^ '`list` (object 4): `list append` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'
pvan_list_append_a-libpd pvan_list_append_a-pdlang:
	compiles $@ $^
pvan_list_append_q-hvcc:
	refused $@ $^ '`list` (object 4): `list append` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

# [list prepend]
pvan_list_prepend-hvcc pvan_list_prepend-libpd pvan_list_prepend-pdlang:
	compiles $@ $^
pvan_list_prepend_a-hvcc:
	refused $@ $^ '`list` (object 4): `list prepend` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'
pvan_list_prepend_a-libpd pvan_list_prepend_a-pdlang:
	compiles $@ $^
pvan_list_prepend_q-hvcc:
	refused $@ $^ '`list` (object 4): `list prepend` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

# [list split]
pvan_list_split-hvcc pvan_list_split-libpd pvan_list_split-pdlang:
	compiles $@ $^
pvan_list_split_a-hvcc:
	refused $@ $^ '`list` (object 4): `list split` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'
pvan_list_split_a-libpd pvan_list_split_a-pdlang:
	compiles $@ $^
pvan_list_split_q-hvcc:
	refused $@ $^ '`list` (object 4): `list split` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

# [list trim]
pvan_list_trim-hvcc pvan_list_trim-libpd pvan_list_trim-pdlang:
	compiles $@ $^
pvan_list_trim_a-hvcc pvan_list_trim_a-libpd pvan_list_trim_a-pdlang:
	compiles $@ $^

# [list length]
pvan_list_length-hvcc pvan_list_length-libpd pvan_list_length-pdlang:
	compiles $@ $^
pvan_list_length_a-hvcc pvan_list_length_a-libpd pvan_list_length_a-pdlang:
	compiles $@ $^

# [list fromsymbol]
pvan_list_fromsymbol-hvcc pvan_list_fromsymbol-libpd pvan_list_fromsymbol-pdlang:
	compiles $@ $^
pvan_list_fromsymbol_a-hvcc:
	refused $@ $^ '`list` (object 4): `list fromsymbol`: hvcc'"'"'s `__list` has no type `fromsymbol` (its types: append prepend split store trim length), so it is not supported'
pvan_list_fromsymbol_a-libpd pvan_list_fromsymbol_a-pdlang:
	refused $@ $^ '`list` (object 4): `list fromsymbol`: a message other than a symbol, or a list led by one (vanilla Pd posts "list fromsymbol: no method for '"'"'bang'"'"'"), is not modelled by the static loadbang schedule'
pvan_list_fromsymbol_q-hvcc:
	refused $@ $^ '`list` (object 4): `list fromsymbol`: hvcc'"'"'s `__list` has no type `fromsymbol` (its types: append prepend split store trim length), so it is not supported'
pvan_list_fromsymbol_q-libpd pvan_list_fromsymbol_q-pdlang:
	refused $@ $^ '`r` (object 6): runtime / host input is outside the static loadbang schedule; the run-time control queue refuses it: control: `@hv __pd_list_fromsymbol` (object 8): `list fromsymbol` / `list tosymbol` on the run-time queue (a list whose length is a run-time symbol'"'"'s, or a symbol made at run time) is not modelled; only the static loadbang schedule lowers them (inside `list`, object 4)'

# [list tosymbol]
pvan_list_tosymbol-hvcc pvan_list_tosymbol-libpd pvan_list_tosymbol-pdlang:
	compiles $@ $^
pvan_list_tosymbol_a-hvcc:
	refused $@ $^ '`list` (object 4): `list tosymbol`: hvcc'"'"'s `__list` has no type `tosymbol` (its types: append prepend split store trim length), so it is not supported'
pvan_list_tosymbol_a-libpd pvan_list_tosymbol_a-pdlang:
	compiles $@ $^
pvan_list_tosymbol_q-hvcc:
	refused $@ $^ '`list` (object 4): `list tosymbol`: hvcc'"'"'s `__list` has no type `tosymbol` (its types: append prepend split store trim length), so it is not supported'

# [list store]
pvan_list_store-hvcc pvan_list_store-libpd pvan_list_store-pdlang:
	compiles $@ $^
pvan_list_store_a-hvcc:
	refused $@ $^ '`list` (object 4): `list store` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'
pvan_list_store_a-libpd pvan_list_store_a-pdlang:
	compiles $@ $^
pvan_list_store_q-hvcc:
	refused $@ $^ '`list` (object 4): `list store` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

# [scalar define]
pvan_scalar_define-hvcc:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "scalar")'
pvan_scalar_define-libpd pvan_scalar_define-pdlang:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_scalar_define_a-hvcc pvan_scalar_define_a-libpd pvan_scalar_define_a-pdlang:
	refused $@ $^ '`scalar` (object 4): is not a supported control target'
pvan_scalar_define_q-hvcc pvan_scalar_define_q-libpd pvan_scalar_define_q-pdlang:
	refused $@ $^ '`scalar` (object 4): is not lowered by the run-time control queue'

# [scalar d]
pvan_scalar_d-hvcc:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "scalar")'
pvan_scalar_d-libpd pvan_scalar_d-pdlang:
	refused $@ $^ '`scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang'"'"'s scope (docs/VANILLA-SCOPE.md, "Excluded")'
pvan_scalar_d_a-hvcc pvan_scalar_d_a-libpd pvan_scalar_d_a-pdlang:
	refused $@ $^ '`scalar` (object 4): is not a supported control target'
pvan_scalar_d_q-hvcc pvan_scalar_d_q-libpd pvan_scalar_d_q-pdlang:
	refused $@ $^ '`scalar` (object 4): is not lowered by the run-time control queue'

# [snake~ in]
pvan_snake_t_in-hvcc pvan_snake_t_in-libpd pvan_snake_t_in-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_in_a-hvcc pvan_snake_t_in_a-libpd pvan_snake_t_in_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_in_q-hvcc pvan_snake_t_in_q-libpd pvan_snake_t_in_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'

# [snake~ out]
pvan_snake_t_out-hvcc pvan_snake_t_out-libpd pvan_snake_t_out-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_out_a-hvcc pvan_snake_t_out_a-libpd pvan_snake_t_out_a-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'
pvan_snake_t_out_q-hvcc pvan_snake_t_out_q-libpd pvan_snake_t_out_q-pdlang:
	refused $@ $^ 'unsupported object class '"'"'snake~'"'"': pdlang does not lower it yet'

# [text define]
pvan_text_define-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_define-libpd pvan_text_define-pdlang:
	refused $@ $^ '`text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `text define` only `click` / `close` here) is not lowered in libpd / pdlang mode'
pvan_text_define_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_define_a-libpd pvan_text_define_a-pdlang:
	compiles $@ $^
pvan_text_define_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text d]
pvan_text_d-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_d-libpd pvan_text_d-pdlang:
	refused $@ $^ '`text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `text define` only `click` / `close` here) is not lowered in libpd / pdlang mode'
pvan_text_d_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_d_a-libpd pvan_text_d_a-pdlang:
	compiles $@ $^
pvan_text_d_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text get]
pvan_text_get-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_get-libpd pvan_text_get-pdlang:
	refused $@ $^ '`text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd'"'"'s box then does nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_get_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control source (loadbang, msg, t, del, bng)'
pvan_text_get_a-libpd pvan_text_get_a-pdlang:
	compiles $@ $^
pvan_text_get_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text set]
pvan_text_set-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_set-libpd pvan_text_set-pdlang:
	refused $@ $^ '`text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd'"'"'s box then does nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_set_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_set_a-libpd pvan_text_set_a-pdlang:
	compiles $@ $^
pvan_text_set_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text insert]
pvan_text_insert-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_insert-libpd pvan_text_insert-pdlang:
	refused $@ $^ '`text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd'"'"'s box then does nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_insert_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_insert_a-libpd pvan_text_insert_a-pdlang:
	compiles $@ $^
pvan_text_insert_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text delete]
pvan_text_delete-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_delete-libpd pvan_text_delete-pdlang:
	refused $@ $^ '`text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd'"'"'s box then does nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_delete_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_delete_a-libpd pvan_text_delete_a-pdlang:
	compiles $@ $^
pvan_text_delete_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text size]
pvan_text_size-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_size-libpd pvan_text_size-pdlang:
	refused $@ $^ '`text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd'"'"'s box then does nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_size_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_size_a-libpd pvan_text_size_a-pdlang:
	compiles $@ $^
pvan_text_size_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text tolist]
pvan_text_tolist-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_tolist-libpd pvan_text_tolist-pdlang:
	refused $@ $^ '`text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd'"'"'s box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_tolist_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_tolist_a-libpd pvan_text_tolist_a-pdlang:
	compiles $@ $^
pvan_text_tolist_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text fromlist]
pvan_text_fromlist-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_fromlist-libpd pvan_text_fromlist-pdlang:
	refused $@ $^ '`text` (object 4): a `text fromlist` without a text name, or a list into it that holds a run-time symbol or a `$$` atom or does not end in `;` or `,` (it writes the whole text from the list), is not lowered in libpd / pdlang mode'
pvan_text_fromlist_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_fromlist_a-libpd pvan_text_fromlist_a-pdlang:
	compiles $@ $^
pvan_text_fromlist_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text search]
pvan_text_search-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_search-libpd pvan_text_search-pdlang:
	refused $@ $^ '`text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd'"'"'s box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_search_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control source (loadbang, msg, t, del, bng)'
pvan_text_search_a-libpd pvan_text_search_a-pdlang:
	compiles $@ $^
pvan_text_search_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [text sequence]
pvan_text_sequence-hvcc:
	refused $@ $^ '`text` (object 4): class `text` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don'"'"'t know how to parse object "text")'
pvan_text_sequence-libpd pvan_text_sequence-pdlang:
	refused $@ $^ '`text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd'"'"'s box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mode'
pvan_text_sequence_a-hvcc:
	refused $@ $^ '`text` (object 4): is not a supported control target'
pvan_text_sequence_a-libpd pvan_text_sequence_a-pdlang:
	compiles $@ $^
pvan_text_sequence_q-hvcc:
	refused $@ $^ '`text` (object 4): is not lowered by the run-time control queue'

# [backtracer]
pvan_backtracer-hvcc pvan_backtracer-libpd pvan_backtracer-pdlang:
	refused $@ $^ 'unknown object class'

# [bindlist]
pvan_bindlist-hvcc pvan_bindlist-libpd pvan_bindlist-pdlang:
	refused $@ $^ 'unknown object class'

# [canvas]
pvan_canvas-hvcc pvan_canvas-libpd pvan_canvas-pdlang:
	refused $@ $^ 'unknown object class'

# [canvasmaker]
pvan_canvasmaker-hvcc pvan_canvasmaker-libpd pvan_canvasmaker-pdlang:
	refused $@ $^ 'unknown object class'

# [clone-inlet]
pvan_clonex2dinlet-hvcc pvan_clonex2dinlet-libpd pvan_clonex2dinlet-pdlang:
	refused $@ $^ 'unknown object class'

# [clone-outlet]
pvan_clonex2doutlet-hvcc pvan_clonex2doutlet-libpd pvan_clonex2doutlet-pdlang:
	refused $@ $^ 'unknown object class'

# [exprproxy]
pvan_exprproxy-hvcc pvan_exprproxy-libpd pvan_exprproxy-pdlang:
	refused $@ $^ 'unknown object class'

# [gatom]
pvan_gatom-hvcc pvan_gatom-libpd pvan_gatom-pdlang:
	refused $@ $^ 'unknown object class'

# [gfxstub]
pvan_gfxstub-hvcc pvan_gfxstub-libpd pvan_gfxstub-pdlang:
	refused $@ $^ 'unknown object class'

# [guiconnect]
pvan_guiconnect-hvcc pvan_guiconnect-libpd pvan_guiconnect-pdlang:
	refused $@ $^ 'unknown object class'

# [message]
pvan_message-hvcc pvan_message-libpd pvan_message-pdlang:
	refused $@ $^ 'unknown object class'

# [messresponder]
pvan_messresponder-hvcc pvan_messresponder-libpd pvan_messresponder-pdlang:
	refused $@ $^ 'unknown object class'

# [objectmaker]
pvan_objectmaker-hvcc pvan_objectmaker-libpd pvan_objectmaker-pdlang:
	refused $@ $^ 'unknown object class'
