# hvcc mode's scope: one row per object or abstraction of mainline hvcc's docs/reference/objects/supported.md, each a
# typical probe of it (patches/hvscope/phvs_*.pd), written by tests/tools/hvcc_scope.py --write (its docstring: the
# probe shapes; docs/HVCC-SCOPE.md). A probe hvcc compiles is a -hvcc row against hvcc's own C (golden/hvcc/), the
# audio `exact` and the print trace `trace` (every control outlet into a [print p145oN]); a probe hvcc refuses is a
# `refused` row with pdlang's diagnostic today, or a `warned` row with its dropped-box warning when pdlang drops the
# box, each with a deviations.tsv line. The line before each rule, `# supported.md <row>, <section>: <name>`, maps the
# supported.md row to the suite row: make validate fails when the mapped rows differ from supported.md's (a new
# supported.md row needs its row here: run the generator again). A row another family judges against hvcc's C
# already is mapped to that row and has no probe here.

# supported.md phvs_noteq-hvcc, Message Objects: !=
# limitations: (note 1)
# vanilla; probe `!= 1`
phvs_noteq-hvcc: golden/hvcc/phvs_noteq.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pct-hvcc, Message Objects: %
# limitations: (note 1)
# vanilla; probe `% 1`
phvs_pct-hvcc: golden/hvcc/phvs_pct.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_amp-hvcc, Message Objects: &
# limitations: (note 1)
# vanilla; probe `& 1`
phvs_amp-hvcc: golden/hvcc/phvs_amp.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ampamp-hvcc, Message Objects: &&
# limitations: (note 1)
# vanilla; probe `&& 1`
phvs_ampamp-hvcc: golden/hvcc/phvs_ampamp.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bar-hvcc, Message Objects: |
# limitations: (note 1)
# vanilla; probe `| 1`
phvs_bar-hvcc: golden/hvcc/phvs_bar.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_barbar-hvcc, Message Objects: ||
# limitations: (note 1)
# vanilla; probe `|| 1`
phvs_barbar-hvcc: golden/hvcc/phvs_barbar.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_times-hvcc, Message Objects: *
# limitations: (note 1)
# vanilla; probe `* 1`
phvs_times-hvcc: golden/hvcc/phvs_times.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_plus-hvcc, Message Objects: +
# limitations: (note 1)
# vanilla; probe `+ 1`
phvs_plus-hvcc: golden/hvcc/phvs_plus.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_minus-hvcc, Message Objects: -
# limitations: (note 1)
# vanilla; probe `- 1`
phvs_minus-hvcc: golden/hvcc/phvs_minus.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_slash-hvcc, Message Objects: /
# limitations: (note 1)
# vanilla; probe `/ 1`
phvs_slash-hvcc: golden/hvcc/phvs_slash.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_lt-hvcc, Message Objects: <
# limitations: (note 1)
# vanilla; probe `< 1`
phvs_lt-hvcc: golden/hvcc/phvs_lt.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ltlt-hvcc, Message Objects: <<
# limitations: (note 1)
# vanilla; probe `<< 1`
phvs_ltlt-hvcc: golden/hvcc/phvs_ltlt.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_lteq-hvcc, Message Objects: <=
# limitations: (note 1)
# vanilla; probe `<= 1`
phvs_lteq-hvcc: golden/hvcc/phvs_lteq.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_eqeq-hvcc, Message Objects: ==
# limitations: (note 1)
# vanilla; probe `== 1`
phvs_eqeq-hvcc: golden/hvcc/phvs_eqeq.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_gt-hvcc, Message Objects: >
# limitations: (note 1)
# vanilla; probe `> 1`
phvs_gt-hvcc: golden/hvcc/phvs_gt.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_gteq-hvcc, Message Objects: >=
# limitations: (note 1)
# vanilla; probe `>= 1`
phvs_gteq-hvcc: golden/hvcc/phvs_gteq.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_gtgt-hvcc, Message Objects: >>
# limitations: (note 1)
# vanilla; probe `>> 1`
phvs_gtgt-hvcc: golden/hvcc/phvs_gtgt.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_abs-hvcc, Message Objects: abs
# vanilla; probe `abs`
phvs_abs-hvcc: golden/hvcc/phvs_abs.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_atan-hvcc, Message Objects: atan
# vanilla; probe `atan`
phvs_atan-hvcc: golden/hvcc/phvs_atan.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_atan2-hvcc, Message Objects: atan2
# limitations: (note 1)
# vanilla; probe `atan2 1`
phvs_atan2-hvcc: golden/hvcc/phvs_atan2.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_b-hvcc, Message Objects: b
# vanilla; probe `b`
phvs_b-hvcc: golden/hvcc/phvs_b.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bang-hvcc, Message Objects: bang
# vanilla; probe `bang`
phvs_bang-hvcc: golden/hvcc/phvs_bang.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bendin-hvcc, Message Objects: bendin
# limitations: only some generators (note 2)
# vanilla; probe `bendin`
phvs_bendin-hvcc: golden/hvcc/phvs_bendin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bendout-hvcc, Message Objects: bendout
# limitations: only some generators (note 2)
# vanilla; probe `bendout`
phvs_bendout-hvcc: golden/hvcc/phvs_bendout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bng-hvcc, Message Objects: bng
# limitations: (note 3)
# vanilla; probe `bng 19 250 50 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000`
phvs_bng-hvcc: golden/hvcc/phvs_bng.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_change-hvcc, Message Objects: change
# vanilla; probe `change 0`
phvs_change-hvcc: golden/hvcc/phvs_change.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_clip-hvcc, Message Objects: clip
# vanilla; probe `clip 0 1`
phvs_clip-hvcc: golden/hvcc/phvs_clip.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cnv-hvcc, Message Objects: cnv
# vanilla; probe `cnv`
phvs_cnv-hvcc: golden/hvcc/phvs_cnv.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cos-hvcc, Message Objects: cos
# vanilla; probe `cos`
phvs_cos-hvcc: golden/hvcc/phvs_cos.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ctlin-hvcc, Message Objects: ctlin
# limitations: only some generators (note 2)
# vanilla; probe `ctlin`
phvs_ctlin-hvcc: golden/hvcc/phvs_ctlin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ctlout-hvcc, Message Objects: ctlout
# limitations: only some generators (note 2)
# vanilla; probe `ctlout`
phvs_ctlout-hvcc: golden/hvcc/phvs_ctlout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_dbtopow-hvcc, Message Objects: dbtopow
# vanilla; probe `dbtopow`
phvs_dbtopow-hvcc: golden/hvcc/phvs_dbtopow.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_dbtorms-hvcc, Message Objects: dbtorms
# vanilla; probe `dbtorms`
phvs_dbtorms-hvcc: golden/hvcc/phvs_dbtorms.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_declare-hvcc, Message Objects: declare
# vanilla; probe `declare`
phvs_declare-hvcc: golden/hvcc/phvs_declare.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_del-hvcc, Message Objects: del
# vanilla; probe `del 100`
phvs_del-hvcc: golden/hvcc/phvs_del.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_delay-hvcc, Message Objects: delay
# limitations: does not accept tempo messages or unit argument
# vanilla; probe `delay 100`
phvs_delay-hvcc: golden/hvcc/phvs_delay.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_div-hvcc, Message Objects: div
# vanilla; probe `div 1`
phvs_div-hvcc: golden/hvcc/phvs_div.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_exp-hvcc, Message Objects: exp
# vanilla; probe `exp`
phvs_exp-hvcc: golden/hvcc/phvs_exp.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_expr-hvcc, Message Objects: expr
# limitations: except some functions. (note 4) Does not support symbol input.
# vanilla; probe `expr $f1+1`
phvs_expr-hvcc: golden/hvcc/phvs_expr.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_f-hvcc, Message Objects: f
# vanilla; probe `f 0`
phvs_f-hvcc: golden/hvcc/phvs_f.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_float-hvcc, Message Objects: float
# vanilla; probe `float 0`
phvs_float-hvcc: golden/hvcc/phvs_float.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_floatatom-hvcc, Message Objects: floatatom
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `floatatom 200 150 5 0 0 0 - - - 0`
phvs_floatatom-hvcc: golden/hvcc/phvs_floatatom.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ftom-hvcc, Message Objects: ftom
# vanilla; probe `ftom`
phvs_ftom-hvcc: golden/hvcc/phvs_ftom.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_hradio-hvcc, Message Objects: hradio
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0`
phvs_hradio-hvcc: golden/hvcc/phvs_hradio.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_hsl-hvcc, Message Objects: hsl
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #c4c4fc #000000 #000000 0 1`
phvs_hsl-hvcc: golden/hvcc/phvs_hsl.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_i-hvcc, Message Objects: i
# vanilla; probe `i 0`
phvs_i-hvcc: golden/hvcc/phvs_i.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_inlet-hvcc, Message Objects: inlet
# vanilla; probe `pd p145w [inlet -> outlet]`
phvs_inlet-hvcc: golden/hvcc/phvs_inlet.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_int-hvcc, Message Objects: int
# vanilla; probe `int 0`
phvs_int-hvcc: golden/hvcc/phvs_int.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_line-hvcc, Message Objects: line
# vanilla; probe `line 0 10`
phvs_line-hvcc: golden/hvcc/phvs_line.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_list-hvcc, Message Objects: list
# limitations: only accepts operation argument (note 5)
# vanilla; probe `list`
phvs_list-hvcc: golden/hvcc/phvs_list.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_loadbang-hvcc, Message Objects: loadbang
# vanilla; probe `loadbang`
phvs_loadbang-hvcc: golden/hvcc/phvs_loadbang.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_log-hvcc, Message Objects: log
# vanilla; probe `log 1` (queue shape: the static route refuses the plain probe)
phvs_log-hvcc: golden/hvcc/phvs_log.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_makenote-hvcc, Message Objects: makenote
# vanilla; probe `makenote 64 100`
phvs_makenote-hvcc: golden/hvcc/phvs_makenote.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_max-hvcc, Message Objects: max
# limitations: (note 1)
# vanilla; probe `max 1`
phvs_max-hvcc: golden/hvcc/phvs_max.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_metro-hvcc, Message Objects: metro
# limitations: does not accept tempo messages or unit argument
# vanilla; probe `metro 100`
phvs_metro-hvcc: golden/hvcc/phvs_metro.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_min-hvcc, Message Objects: min
# limitations: (note 1)
# vanilla; probe `min 1`
phvs_min-hvcc: golden/hvcc/phvs_min.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_midiin-hvcc, Message Objects: midiin
# limitations: only some generators (note 2)
# vanilla; probe `midiin`
phvs_midiin-hvcc: golden/hvcc/phvs_midiin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_midiout-hvcc, Message Objects: midiout
# limitations: only some generators (note 2)
# vanilla; probe `midiout`
phvs_midiout-hvcc: golden/hvcc/phvs_midiout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_midirealtimein-hvcc, Message Objects: midirealtimein
# limitations: only some generators (note 2)
# vanilla; probe `midirealtimein`
phvs_midirealtimein-hvcc: golden/hvcc/phvs_midirealtimein.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_mod-hvcc, Message Objects: mod
# vanilla; probe `mod 1`
phvs_mod-hvcc: golden/hvcc/phvs_mod.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_moses-hvcc, Message Objects: moses
# vanilla; probe `moses 0.5`
phvs_moses-hvcc: golden/hvcc/phvs_moses.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_mtof-hvcc, Message Objects: mtof
# vanilla; probe `mtof`
phvs_mtof-hvcc: golden/hvcc/phvs_mtof.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_nbx-hvcc, Message Objects: nbx
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256`
phvs_nbx-hvcc: golden/hvcc/phvs_nbx.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_notein-hvcc, Message Objects: notein
# limitations: only some generators (note 2)
# vanilla; probe `notein`
phvs_notein-hvcc: golden/hvcc/phvs_notein.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_noteout-hvcc, Message Objects: noteout
# limitations: only some generators (note 2)
# vanilla; probe `noteout`
phvs_noteout-hvcc: golden/hvcc/phvs_noteout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_outlet-hvcc, Message Objects: outlet
# vanilla; probe `pd p145w [inlet -> outlet]`
phvs_outlet-hvcc: golden/hvcc/phvs_outlet.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pack-hvcc, Message Objects: pack
# limitations: no symbol on first inlet
# vanilla; probe `pack f f`
phvs_pack-hvcc: golden/hvcc/phvs_pack.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pgmin-hvcc, Message Objects: pgmin
# limitations: only some generators (note 2)
# vanilla; probe `pgmin`
phvs_pgmin-hvcc: golden/hvcc/phvs_pgmin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pgmout-hvcc, Message Objects: pgmout
# limitations: only some generators (note 2)
# vanilla; probe `pgmout`
phvs_pgmout-hvcc: golden/hvcc/phvs_pgmout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pd-hvcc, Message Objects: pd
# vanilla; probe `pd p145w [inlet~ -> *~ 1 -> outlet~]`
# hvcc's C renders silence for this probe (the signal through the pass-through sub-patch is dropped),
# where Pd and hvcc mode are heard: judged against libpd's golden (docs/DESIGN-compat.md
# "A constant or oscillator through a pass-through sub-patch")
phvs_pd-hvcc: golden/libpd/phvs_pd.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pipe-hvcc, Message Objects: pipe
# vanilla; probe `pipe 100`
phvs_pipe-hvcc: golden/hvcc/phvs_pipe.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_poly-hvcc, Message Objects: poly
# vanilla; probe `poly 4`
phvs_poly-hvcc: golden/hvcc/phvs_poly.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_polytouchin-hvcc, Message Objects: polytouchin
# limitations: only some generators (note 2)
# vanilla; probe `polytouchin`
phvs_polytouchin-hvcc: golden/hvcc/phvs_polytouchin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_polytouchout-hvcc, Message Objects: polytouchout
# limitations: only some generators (note 2)
# vanilla; probe `polytouchout`
phvs_polytouchout-hvcc: golden/hvcc/phvs_polytouchout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pow-hvcc, Message Objects: pow
# limitations: (note 1)
# vanilla; probe `pow 1`
phvs_pow-hvcc: golden/hvcc/phvs_pow.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_powtodb-hvcc, Message Objects: powtodb
# vanilla; probe `powtodb`
phvs_powtodb-hvcc: golden/hvcc/phvs_powtodb.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_print-hvcc, Message Objects: print
# vanilla; probe `print p145p`
phvs_print-hvcc: golden/hvcc/phvs_print.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_r-hvcc, Message Objects: r
# vanilla; probe `r p145r`
phvs_r-hvcc: golden/hvcc/phvs_r.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_random-hvcc, Message Objects: random
# vanilla; probe `random 10`
phvs_random-hvcc: golden/hvcc/phvs_random.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_receive-hvcc, Message Objects: receive
# vanilla; probe `receive p145r`
phvs_receive-hvcc: golden/hvcc/phvs_receive.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rmstodb-hvcc, Message Objects: rmstodb
# vanilla; probe `rmstodb`
phvs_rmstodb-hvcc: golden/hvcc/phvs_rmstodb.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_route-hvcc, Message Objects: route
# limitations: right inlet not supported
# vanilla; probe `route 1`
phvs_route-hvcc: golden/hvcc/phvs_route.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_s-hvcc, Message Objects: s
# vanilla; probe `s p145r`
phvs_s-hvcc: golden/hvcc/phvs_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sel-hvcc, Message Objects: sel
# vanilla; probe `sel 1`
phvs_sel-hvcc: golden/hvcc/phvs_sel.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_select-hvcc, Message Objects: select
# limitations: right inlet not supported
# vanilla; probe `select 1`
phvs_select-hvcc: golden/hvcc/phvs_select.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_send-hvcc, Message Objects: send
# vanilla; probe `send p145r`
phvs_send-hvcc: golden/hvcc/phvs_send.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sin-hvcc, Message Objects: sin
# vanilla; probe `sin`
phvs_sin-hvcc: golden/hvcc/phvs_sin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_spigot-hvcc, Message Objects: spigot
# vanilla; probe `spigot 1`
phvs_spigot-hvcc: golden/hvcc/phvs_spigot.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sqrt-hvcc, Message Objects: sqrt
# vanilla; probe `sqrt`
phvs_sqrt-hvcc: golden/hvcc/phvs_sqrt.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_stripnote-hvcc, Message Objects: stripnote
# vanilla; probe `stripnote`
phvs_stripnote-hvcc: golden/hvcc/phvs_stripnote.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_swap-hvcc, Message Objects: swap
# vanilla; probe `swap 1`
phvs_swap-hvcc: golden/hvcc/phvs_swap.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_symbol-hvcc, Message Objects: symbol
# vanilla; probe `symbol`
phvs_symbol-hvcc: golden/hvcc/phvs_symbol.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_symbolatom-hvcc, Message Objects: symbolatom
# vanilla; probe `symbolatom 200 150 10 0 0 0 - - - 0`
phvs_symbolatom-hvcc: golden/hvcc/phvs_symbolatom.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_t-hvcc, Message Objects: t
# limitations: does not support `l/list` or `p/pointer` arguments
# vanilla; probe `t b f`
phvs_t-hvcc: golden/hvcc/phvs_t.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_table-hvcc, Message Objects: table
# vanilla; probe `table p145t 64`
phvs_table-hvcc: golden/hvcc/phvs_table.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabread-hvcc, Message Objects: tabread
# vanilla; probe `tabread p145t`
phvs_tabread-hvcc: golden/hvcc/phvs_tabread.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabwrite-hvcc, Message Objects: tabwrite
# vanilla; probe `tabwrite p145t`
phvs_tabwrite-hvcc: golden/hvcc/phvs_tabwrite.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tan-hvcc, Message Objects: tan
# vanilla; probe `tan`
phvs_tan-hvcc: golden/hvcc/phvs_tan.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tgl-hvcc, Message Objects: tgl
# limitations: (note 3)
# vanilla; probe `tgl 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1`
phvs_tgl-hvcc: golden/hvcc/phvs_tgl.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_timer-hvcc, Message Objects: timer
# limitations: does not accept tempo messages or unit argument
# vanilla; probe `timer`
phvs_timer-hvcc: golden/hvcc/phvs_timer.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_touchin-hvcc, Message Objects: touchin
# limitations: only some generators (note 2)
# vanilla; probe `touchin`
phvs_touchin-hvcc: golden/hvcc/phvs_touchin.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_touchout-hvcc, Message Objects: touchout
# limitations: only some generators (note 2)
# vanilla; probe `touchout`
phvs_touchout-hvcc: golden/hvcc/phvs_touchout.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_trigger-hvcc, Message Objects: trigger
# limitations: does not support `l/list` or `p/pointer` arguments
# vanilla; probe `trigger b f`
phvs_trigger-hvcc: golden/hvcc/phvs_trigger.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_unpack-hvcc, Message Objects: unpack
# limitations: no initialization e.g. `[unpack 0 0]`
# vanilla; probe `unpack f f`
phvs_unpack-hvcc: golden/hvcc/phvs_unpack.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_until-hvcc, Message Objects: until
# vanilla; probe `until`
phvs_until-hvcc: golden/hvcc/phvs_until.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_vradio-hvcc, Message Objects: vradio
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0`
phvs_vradio-hvcc: golden/hvcc/phvs_vradio.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_vsl-hvcc, Message Objects: vsl
# limitations: converted to `[f ]` (note 3)
# vanilla; probe `vsl 15 128 0 1 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1`
phvs_vsl-hvcc: golden/hvcc/phvs_vsl.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_wrap-hvcc, Message Objects: wrap
# vanilla; probe `wrap`
phvs_wrap-hvcc: golden/hvcc/phvs_wrap.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_times_s-hvcc, Signal Objects: *~
# vanilla; probe `*~ 0.5`
phvs_times_s-hvcc: golden/hvcc/phvs_times_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_plus_s-hvcc, Signal Objects: +~
# vanilla; probe `+~ 1`
phvs_plus_s-hvcc: golden/hvcc/phvs_plus_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_minus_s-hvcc, Signal Objects: -~
# vanilla; probe `-~ 1`
phvs_minus_s-hvcc: golden/hvcc/phvs_minus_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_slash_s-hvcc, Signal Objects: /~
# vanilla; probe `/~ 2`
phvs_slash_s-hvcc: golden/hvcc/phvs_slash_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_abs_s-hvcc, Signal Objects: abs~
# vanilla; probe `abs~`
phvs_abs_s-hvcc: golden/hvcc/phvs_abs_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_adc_s-hvcc, Signal Objects: adc~
# vanilla; probe `adc~ 1 2`
phvs_adc_s-hvcc: golden/hvcc/phvs_adc_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bang_s-hvcc, Signal Objects: bang~
# vanilla; probe `bang~`
phvs_bang_s-hvcc: golden/hvcc/phvs_bang_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_biquad_s-hvcc, Signal Objects: biquad~
# vanilla; probe `biquad~ 0 0 1 0 0`
phvs_biquad_s-hvcc: golden/hvcc/phvs_biquad_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_block_s-hvcc, Signal Objects: block~
# limitations: Allowed to be used, but completely ignored.
# vanilla; probe `block~ 64`
phvs_block_s-hvcc: golden/hvcc/phvs_block_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bp_s-hvcc, Signal Objects: bp~
# vanilla; probe `bp~ 1000 5`
phvs_bp_s-hvcc: golden/hvcc/phvs_bp_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_catch_s-hvcc, Signal Objects: catch~
# vanilla; probe `catch~ p145c`
phvs_catch_s-hvcc: golden/hvcc/phvs_catch_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_clip_s-hvcc, Signal Objects: clip~
# vanilla; probe `clip~ -1 1`
phvs_clip_s-hvcc: golden/hvcc/phvs_clip_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_complex_mod_s-hvcc, Signal Objects: complex-mod~
# pd extra abstraction; probe `complex-mod~`
phvs_complex_mod_s-hvcc: golden/hvcc/phvs_complex_mod_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cos_s-hvcc, Signal Objects: cos~
# vanilla; probe `cos~`
phvs_cos_s-hvcc: golden/hvcc/phvs_cos_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cpole_s-hvcc, Signal Objects: cpole~
# vanilla; probe `cpole~ 0.9 0`
phvs_cpole_s-hvcc: golden/hvcc/phvs_cpole_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_czero_rev_s-hvcc, Signal Objects: czero_rev~
# limitations: arguments and control connections are ignored
# vanilla; probe `czero_rev~ 0.9 0`
phvs_czero_rev_s-hvcc: golden/hvcc/phvs_czero_rev_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_czero_s-hvcc, Signal Objects: czero~
# limitations: arguments and control connections are ignored
# vanilla; probe `czero~ 0.9 0`
phvs_czero_s-hvcc: golden/hvcc/phvs_czero_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_dac_s-hvcc, Signal Objects: dac~
# vanilla; probe `dac~ 1 2`
phvs_dac_s-hvcc: golden/hvcc/phvs_dac_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_dbtopow_s-hvcc, Signal Objects: dbtopow~
# vanilla; probe `dbtopow~`
phvs_dbtopow_s-hvcc: golden/hvcc/phvs_dbtopow_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_dbtorms_s-hvcc, Signal Objects: dbtorms~
# vanilla; probe `dbtorms~`
phvs_dbtorms_s-hvcc: golden/hvcc/phvs_dbtorms_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_delread_s-hvcc, Signal Objects: delread~
# vanilla; probe `delread~ p145d 10`
phvs_delread_s-hvcc: golden/hvcc/phvs_delread_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_delread4_s-hvcc, Signal Objects: delread4~
# vanilla; probe `delread4~ p145d`
phvs_delread4_s-hvcc: golden/hvcc/phvs_delread4_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_delwrite_s-hvcc, Signal Objects: delwrite~
# vanilla; probe `delwrite~ p145d 100`
phvs_delwrite_s-hvcc: golden/hvcc/phvs_delwrite_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_env_s-hvcc, Signal Objects: env~
# vanilla; probe `env~ 1024`
phvs_env_s-hvcc: golden/hvcc/phvs_env_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_exp_s-hvcc, Signal Objects: exp~
# vanilla; probe `exp~`
phvs_exp_s-hvcc: golden/hvcc/phvs_exp_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_expr_s-hvcc, Signal Objects: expr~
# limitations: except some functions. (note 1) Only supports signal inputs. Does not work with SIMD optimizations!
# vanilla; probe `expr~ $v1+1`
phvs_expr_s-hvcc: golden/hvcc/phvs_expr_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_ftom_s-hvcc, Signal Objects: ftom~
# vanilla; probe `ftom~`
phvs_ftom_s-hvcc: golden/hvcc/phvs_ftom_s.out
	exact $@ $^
	trace $@ $^

# supported.md philbert_abs-hvcc, Signal Objects: hilbert~
# the row of cases/hvhilbert.mk: hilbert~ loaded, both outlets into dac~

# supported.md phvs_hip_s-hvcc, Signal Objects: hip~
# vanilla; probe `hip~ 10`
phvs_hip_s-hvcc: golden/hvcc/phvs_hip_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_inlet_s-hvcc, Signal Objects: inlet~
# vanilla; probe `pd p145w [inlet~ -> *~ 1 -> outlet~]`
# hvcc's C renders silence for this probe (the signal through the pass-through sub-patch is dropped),
# where Pd and hvcc mode are heard: judged against libpd's golden (docs/DESIGN-compat.md
# "A constant or oscillator through a pass-through sub-patch")
phvs_inlet_s-hvcc: golden/libpd/phvs_inlet_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_line_s-hvcc, Signal Objects: line~
# vanilla; probe `line~`
phvs_line_s-hvcc: golden/hvcc/phvs_line_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_lop_s-hvcc, Signal Objects: lop~
# limitations: right inlet does not support signals
# vanilla; probe `lop~ 1000 (right inlet unconnected)`
phvs_lop_s-hvcc: golden/hvcc/phvs_lop_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_max_s-hvcc, Signal Objects: max~
# vanilla; probe `max~ 0`
phvs_max_s-hvcc: golden/hvcc/phvs_max_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_min_s-hvcc, Signal Objects: min~
# vanilla; probe `min~ 0`
phvs_min_s-hvcc: golden/hvcc/phvs_min_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_mtof_s-hvcc, Signal Objects: mtof~
# vanilla; probe `mtof~`
phvs_mtof_s-hvcc: golden/hvcc/phvs_mtof_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_noise_s-hvcc, Signal Objects: noise~
# vanilla; probe `noise~`
phvs_noise_s-hvcc: golden/hvcc/phvs_noise_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_osc_s-hvcc, Signal Objects: osc~
# vanilla; probe `osc~ 440`
phvs_osc_s-hvcc: golden/hvcc/phvs_osc_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_outlet_s-hvcc, Signal Objects: outlet~
# vanilla; probe `pd p145w [inlet~ -> *~ 1 -> outlet~]`
# hvcc's C renders silence for this probe (the signal through the pass-through sub-patch is dropped),
# where Pd and hvcc mode are heard: judged against libpd's golden (docs/DESIGN-compat.md
# "A constant or oscillator through a pass-through sub-patch")
phvs_outlet_s-hvcc: golden/libpd/phvs_outlet_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_phasor_s-hvcc, Signal Objects: phasor~
# vanilla; probe `phasor~ 440`
phvs_phasor_s-hvcc: golden/hvcc/phvs_phasor_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_powtodb_s-hvcc, Signal Objects: powtodb~
# vanilla; probe `powtodb~`
phvs_powtodb_s-hvcc: golden/hvcc/phvs_powtodb_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pow_s-hvcc, Signal Objects: pow~
# vanilla; probe `pow~ 2`
phvs_pow_s-hvcc: golden/hvcc/phvs_pow_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_q8_rsqrt_s-hvcc, Signal Objects: q8_rsqrt~
# vanilla; probe `q8_rsqrt~`
phvs_q8_rsqrt_s-hvcc: golden/hvcc/phvs_q8_rsqrt_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_q8_sqrt_s-hvcc, Signal Objects: q8_sqrt~
# vanilla; probe `q8_sqrt~`
phvs_q8_sqrt_s-hvcc: golden/hvcc/phvs_q8_sqrt_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_receive_s-hvcc, Signal Objects: receive~
# vanilla; probe `receive~ p145s`
phvs_receive_s-hvcc: golden/hvcc/phvs_receive_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rmstodb_s-hvcc, Signal Objects: rmstodb~
# vanilla; probe `rmstodb~`
phvs_rmstodb_s-hvcc: golden/hvcc/phvs_rmstodb_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rpole_s-hvcc, Signal Objects: rpole~
# vanilla; probe `rpole~ 0.9`
phvs_rpole_s-hvcc: golden/hvcc/phvs_rpole_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rsqrt_s-hvcc, Signal Objects: rsqrt~
# vanilla; probe `rsqrt~`
phvs_rsqrt_s-hvcc: golden/hvcc/phvs_rsqrt_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rzero_rev_s-hvcc, Signal Objects: rzero_rev~
# limitations: arguments and control connections are ignored
# vanilla; probe `rzero_rev~ 0.9`
phvs_rzero_rev_s-hvcc: golden/hvcc/phvs_rzero_rev_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rzero_s-hvcc, Signal Objects: rzero~
# limitations: arguments and control connections are ignored
# vanilla; probe `rzero~ 0.9`
phvs_rzero_s-hvcc: golden/hvcc/phvs_rzero_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_r_s-hvcc, Signal Objects: r~
# vanilla; probe `r~ p145s`
phvs_r_s-hvcc: golden/hvcc/phvs_r_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_samphold_s-hvcc, Signal Objects: samphold~
# vanilla; probe `samphold~`
phvs_samphold_s-hvcc: golden/hvcc/phvs_samphold_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_samplerate_s-hvcc, Signal Objects: samplerate~
# vanilla; probe `samplerate~`
phvs_samplerate_s-hvcc: golden/hvcc/phvs_samplerate_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_send_s-hvcc, Signal Objects: send~
# vanilla; probe `send~ p145s`
phvs_send_s-hvcc: golden/hvcc/phvs_send_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sig_s-hvcc, Signal Objects: sig~
# vanilla; probe `sig~ 1`
phvs_sig_s-hvcc: golden/hvcc/phvs_sig_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_snapshot_s-hvcc, Signal Objects: snapshot~
# limitations: outputs on the next audiocycle. does not support `[set(` messages.
# vanilla; probe `snapshot~`
phvs_snapshot_s-hvcc: golden/hvcc/phvs_snapshot_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sqrt_s-hvcc, Signal Objects: sqrt~
# vanilla; probe `sqrt~`
phvs_sqrt_s-hvcc: golden/hvcc/phvs_sqrt_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_s_s-hvcc, Signal Objects: s~
# vanilla; probe `s~ p145s`
phvs_s_s-hvcc: golden/hvcc/phvs_s_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabosc4_s-hvcc, Signal Objects: tabosc4~
# vanilla; probe `tabosc4~ p145t`
phvs_tabosc4_s-hvcc: golden/hvcc/phvs_tabosc4_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabplay_s-hvcc, Signal Objects: tabplay~
# vanilla; probe `tabplay~ p145t`
phvs_tabplay_s-hvcc: golden/hvcc/phvs_tabplay_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabread4_s-hvcc, Signal Objects: tabread4~
# limitations: right inlet does not do anything
# vanilla; probe `tabread4~ p145t`
phvs_tabread4_s-hvcc: golden/hvcc/phvs_tabread4_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabread_s-hvcc, Signal Objects: tabread~
# vanilla; probe `tabread~ p145t`
phvs_tabread_s-hvcc: golden/hvcc/phvs_tabread_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tabwrite_s-hvcc, Signal Objects: tabwrite~
# vanilla; probe `tabwrite~ p145t`
phvs_tabwrite_s-hvcc: golden/hvcc/phvs_tabwrite_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_threshold_s-hvcc, Signal Objects: threshold~
# vanilla; probe `threshold~ 0.5 10 0.1 10`
phvs_threshold_s-hvcc: golden/hvcc/phvs_threshold_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_throw_s-hvcc, Signal Objects: throw~
# vanilla; probe `throw~ p145c`
phvs_throw_s-hvcc: golden/hvcc/phvs_throw_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_vcf_s-hvcc, Signal Objects: vcf~
# vanilla; probe `vcf~ 1`
phvs_vcf_s-hvcc: golden/hvcc/phvs_vcf_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_vd_s-hvcc, Signal Objects: vd~
# vanilla; probe `vd~ p145d`
phvs_vd_s-hvcc: golden/hvcc/phvs_vd_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_wrap_s-hvcc, Signal Objects: wrap~
# vanilla; probe `wrap~`
phvs_wrap_s-hvcc: golden/hvcc/phvs_wrap_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_acosh_s-hvcc, Cyclone: acosh~
# hvcc libs/cyclone; probe `acosh~`
phvs_acosh_s-hvcc: golden/hvcc/phvs_acosh_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_acos_s-hvcc, Cyclone: acos~
# hvcc libs/cyclone; probe `acos~`
phvs_acos_s-hvcc: golden/hvcc/phvs_acos_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_asinh_s-hvcc, Cyclone: asinh~
# hvcc libs/cyclone; probe `asinh~`
phvs_asinh_s-hvcc: golden/hvcc/phvs_asinh_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_asin_s-hvcc, Cyclone: asin~
# hvcc libs/cyclone; probe `asin~`
phvs_asin_s-hvcc: golden/hvcc/phvs_asin_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_atan2_s-hvcc, Cyclone: atan2~
# hvcc libs/cyclone; probe `atan2~`
phvs_atan2_s-hvcc: golden/hvcc/phvs_atan2_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_atanh_s-hvcc, Cyclone: atanh~
# hvcc libs/cyclone; probe `atanh~`
phvs_atanh_s-hvcc: golden/hvcc/phvs_atanh_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_atan_s-hvcc, Cyclone: atan~
# hvcc libs/cyclone; probe `atan~`
phvs_atan_s-hvcc: golden/hvcc/phvs_atan_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bitand_s-hvcc, Cyclone: bitand~
# limitations: only supports mode 1
# hvcc libs/cyclone; probe `bitand~ 0 1`
phvs_bitand_s-hvcc: golden/hvcc/phvs_bitand_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bitor_s-hvcc, Cyclone: bitor~
# limitations: only supports mode 1
# hvcc libs/cyclone; probe `bitor~ 0 1`
phvs_bitor_s-hvcc: golden/hvcc/phvs_bitor_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bitnot_s-hvcc, Cyclone: bitnot~
# limitations: only supports mode 1
# hvcc libs/cyclone; probe `bitnot~ 1`
phvs_bitnot_s-hvcc: golden/hvcc/phvs_bitnot_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bitsafe_s-hvcc, Cyclone: bitsafe~
# hvcc libs/cyclone; probe `bitsafe~`
phvs_bitsafe_s-hvcc: golden/hvcc/phvs_bitsafe_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_bitxor_s-hvcc, Cyclone: bitxor~
# limitations: only supports mode 1
# hvcc libs/cyclone; probe `bitxor~ 0 1`
phvs_bitxor_s-hvcc: golden/hvcc/phvs_bitxor_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cartopol_s-hvcc, Cyclone: cartopol~
# hvcc libs/cyclone; probe `cartopol~`
phvs_cartopol_s-hvcc: golden/hvcc/phvs_cartopol_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_cosh_s-hvcc, Cyclone: cosh~
# hvcc libs/cyclone; probe `cosh~`
phvs_cosh_s-hvcc: golden/hvcc/phvs_cosh_s.out
	snr $@ $^ 142.24
	trace $@ $^

# supported.md phvs_cosx_s-hvcc, Cyclone: cosx~
# hvcc libs/cyclone; probe `cosx~`
phvs_cosx_s-hvcc: golden/hvcc/phvs_cosx_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_equals_s-hvcc, Cyclone: equals~
# limitations: alias: ==~
# hvcc built-in (pd2hv PdBinopObject); probe `equals~`
phvs_equals_s-hvcc: golden/hvcc/phvs_equals_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_greaterthaneq_s-hvcc, Cyclone: greaterthaneq~
# limitations: alias: >=~
# hvcc built-in (pd2hv PdBinopObject); probe `greaterthaneq~`
phvs_greaterthaneq_s-hvcc: golden/hvcc/phvs_greaterthaneq_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_greaterthan_s-hvcc, Cyclone: greaterthan~
# limitations: alias: >~
# hvcc built-in (pd2hv PdBinopObject); probe `greaterthan~`
phvs_greaterthan_s-hvcc: golden/hvcc/phvs_greaterthan_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_lessthaneq_s-hvcc, Cyclone: lessthaneq~
# limitations: alias: <=~
# hvcc built-in (pd2hv PdBinopObject); probe `lessthaneq~`
phvs_lessthaneq_s-hvcc: golden/hvcc/phvs_lessthaneq_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_lessthan_s-hvcc, Cyclone: lessthan~
# limitations: alias: <~
# hvcc built-in (pd2hv PdBinopObject); probe `lessthan~`
phvs_lessthan_s-hvcc: golden/hvcc/phvs_lessthan_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_notequals_s-hvcc, Cyclone: notequals~
# limitations: alias: !=~
# hvcc built-in (pd2hv PdBinopObject); probe `notequals~`
phvs_notequals_s-hvcc: golden/hvcc/phvs_notequals_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_poltocar_s-hvcc, Cyclone: poltocar~
# hvcc libs/cyclone; probe `poltocar~`
phvs_poltocar_s-hvcc: golden/hvcc/phvs_poltocar_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sinh_s-hvcc, Cyclone: sinh~
# hvcc libs/cyclone; probe `sinh~`
phvs_sinh_s-hvcc: golden/hvcc/phvs_sinh_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_sinx_s-hvcc, Cyclone: sinx~
# hvcc libs/cyclone; probe `sinx~`
phvs_sinx_s-hvcc: golden/hvcc/phvs_sinx_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tanh_s-hvcc, Cyclone: tanh~
# hvcc libs/cyclone; probe `tanh~`
phvs_tanh_s-hvcc: golden/hvcc/phvs_tanh_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_tanx_s-hvcc, Cyclone: tanx~
# hvcc libs/cyclone; probe `tanx~`
phvs_tanx_s-hvcc: golden/hvcc/phvs_tanx_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_else_knob-hvcc, Other externals: else/knob
# limitations: converted to `[f ]` (note 1)
# hvcc libs/else; probe `else/knob 50 0 127 0 0 empty empty`
phvs_else_knob-hvcc: golden/hvcc/phvs_else_knob.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_else_popmenu-hvcc, Other externals: else/popmenu
# limitations: converted to `[f ]` (note 1)
# hvcc libs/else; probe `else/popmenu 128 16 12 #ffffff #000000 0 empty empty`
phvs_else_popmenu-hvcc: golden/hvcc/phvs_else_popmenu.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_pdnam_s-hvcc, Other externals: pdnam~
# limitations: only supports WaveNet models Nano, Feather, Lite, and Standard
# hvcc libs/heavy (needs a .nam model file; hvcc's checkout has none); probe `pdnam~ p162.nam`
# hvcc: error: hvcc rc=1 FileNotFoundError: [Errno 2] No such file or directory: 'p162.nam'
phvs_pdnam_s-hvcc:
	refused $@ $^ 'unsupported object class '"'"'pdnam~'"'"': pdlang does not lower it yet'

# supported.md phvs_else_above-hvcc, Supported Abstractions: else/above
# not shipped by hvcc or Pd; probe `else/above (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/above". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_above-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/above'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_add-hvcc, Supported Abstractions: else/add
# not shipped by hvcc or Pd; probe `else/add (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/add". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_add-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/add'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_avg-hvcc, Supported Abstractions: else/avg
# not shipped by hvcc or Pd; probe `else/avg (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/avg". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_avg-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/avg'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_car2pol-hvcc, Supported Abstractions: else/car2pol
# not shipped by hvcc or Pd; probe `else/car2pol (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/car2pol". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_car2pol-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/car2pol'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_sysrt_in-hvcc, Supported Abstractions: else/sysrt.in
# not shipped by hvcc or Pd; probe `else/sysrt.in (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/sysrt.in". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_sysrt_in-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/sysrt.in'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_sysrt_out-hvcc, Supported Abstractions: else/sysrt.out
# not shipped by hvcc or Pd; probe `else/sysrt.out (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/sysrt.out". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_sysrt_out-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/sysrt.out'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_else_trig2bang-hvcc, Supported Abstractions: else/trig2bang
# not shipped by hvcc or Pd; probe `else/trig2bang (bare, unconnected)`
# hvcc: error: in "" @ (x:0, y:0): Don't know how to parse object "else/trig2bang". Is it an object supported by Heavy? Is it an abstraction? Have the search paths been correctly configured?
phvs_else_trig2bang-hvcc:
	warned $@ $^ 'unknown object class '"'"'else/trig2bang'"'"': the box has no connection and is dropped [-Wdropped-unknown-class]'

# supported.md phvs_rev1_s-hvcc, Supported Abstractions: rev1~
# pd extra abstraction; probe `rev1~`
phvs_rev1_s-hvcc: golden/hvcc/phvs_rev1_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rev2_s-hvcc, Supported Abstractions: rev2~
# pd extra abstraction; probe `rev2~ 100 90 3000 20`
phvs_rev2_s-hvcc: golden/hvcc/phvs_rev2_s.out
	exact $@ $^
	trace $@ $^

# supported.md phvs_rev3_s-hvcc, Supported Abstractions: rev3~
# pd extra abstraction; probe `rev3~ 100 90 3000 20`
phvs_rev3_s-hvcc: golden/hvcc/phvs_rev3_s.out
	exact $@ $^
	trace $@ $^
