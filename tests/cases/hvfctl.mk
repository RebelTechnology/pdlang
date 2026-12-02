# pdlang's hvcc-mode print probes of the form inventory's first five batches (harness/forms/: `delay`, `metro`,
# `float`; `pack`, `unpack`, `route`, `select`, `trigger`, `moses`, `spigot`, control `line`; `int`, `change`,
# `swap`, control `clip`, `pipe`, `timer`; `random`, `send` / `receive`, `symbol`, `bang`, `print`, control `mtof`;
# the control binops `+ - * / div mod % pow`, with and without arguments, their cold inlets, lists and edge values),
# each run from its own loadbang, vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md). Each
# patch is a verbatim copy of a probe in harness/forms/probes/, which harness/irdiff_mode.sh and unit tests still
# read; none loads an abstraction. Every row's trace is line-exact and its audio exact, each also on wasm32 and
# thumbv7em (the derived rows). Each probe had a hand-written trace beside it covering its first ITERS x 1024 frames
# (1 to 100 blocks of 1024), which its golden's trace equals line for line over those frames; the golden renders
# FRAMES frames, and the two rows whose hand trace ran longer (f72_tm14, 49 blocks, and f70_met01, 100) render
# that long (their .frames markers).

# `delay` / `del` (batch 1's forms, f70_del*).
hvfctl-f70_del01-hvcc: golden/hvcc/hvfctl-f70_del01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del02-hvcc: golden/hvcc/hvfctl-f70_del02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del03-hvcc: golden/hvcc/hvfctl-f70_del03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del04-hvcc: golden/hvcc/hvfctl-f70_del04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del05-hvcc: golden/hvcc/hvfctl-f70_del05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del06-hvcc: golden/hvcc/hvfctl-f70_del06.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del07-hvcc: golden/hvcc/hvfctl-f70_del07.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del08-hvcc: golden/hvcc/hvfctl-f70_del08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del09-hvcc: golden/hvcc/hvfctl-f70_del09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del10-hvcc: golden/hvcc/hvfctl-f70_del10.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del11-hvcc: golden/hvcc/hvfctl-f70_del11.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del12-hvcc: golden/hvcc/hvfctl-f70_del12.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del13-hvcc: golden/hvcc/hvfctl-f70_del13.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del16-hvcc: golden/hvcc/hvfctl-f70_del16.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del17-hvcc: golden/hvcc/hvfctl-f70_del17.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del18-hvcc: golden/hvcc/hvfctl-f70_del18.out
	exact $@ $^
	trace $@ $^

# `metro` (batch 1's forms, f70_met*).
hvfctl-f70_met01-hvcc: golden/hvcc/hvfctl-f70_met01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met02-hvcc: golden/hvcc/hvfctl-f70_met02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met03-hvcc: golden/hvcc/hvfctl-f70_met03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met04-hvcc: golden/hvcc/hvfctl-f70_met04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met05-hvcc: golden/hvcc/hvfctl-f70_met05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met06-hvcc: golden/hvcc/hvfctl-f70_met06.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met07-hvcc: golden/hvcc/hvfctl-f70_met07.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met08-hvcc: golden/hvcc/hvfctl-f70_met08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met09-hvcc: golden/hvcc/hvfctl-f70_met09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met10-hvcc: golden/hvcc/hvfctl-f70_met10.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met13-hvcc: golden/hvcc/hvfctl-f70_met13.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met14-hvcc: golden/hvcc/hvfctl-f70_met14.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met15-hvcc: golden/hvcc/hvfctl-f70_met15.out
	exact $@ $^
	trace $@ $^

# `float` / `f` (batch 1's forms, f70_flt*).
hvfctl-f70_flt01-hvcc: golden/hvcc/hvfctl-f70_flt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt02-hvcc: golden/hvcc/hvfctl-f70_flt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt03-hvcc: golden/hvcc/hvfctl-f70_flt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt04-hvcc: golden/hvcc/hvfctl-f70_flt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt05-hvcc: golden/hvcc/hvfctl-f70_flt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt08-hvcc: golden/hvcc/hvfctl-f70_flt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt09-hvcc: golden/hvcc/hvfctl-f70_flt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt14-hvcc: golden/hvcc/hvfctl-f70_flt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt15-hvcc: golden/hvcc/hvfctl-f70_flt15.out
	exact $@ $^
	trace $@ $^

# `pack` (batch 2's forms, f71_pk*).
hvfctl-f71_pk01-hvcc: golden/hvcc/hvfctl-f71_pk01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk02-hvcc: golden/hvcc/hvfctl-f71_pk02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk03-hvcc: golden/hvcc/hvfctl-f71_pk03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk04-hvcc: golden/hvcc/hvfctl-f71_pk04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk05-hvcc: golden/hvcc/hvfctl-f71_pk05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk06-hvcc: golden/hvcc/hvfctl-f71_pk06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk07-hvcc: golden/hvcc/hvfctl-f71_pk07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk08-hvcc: golden/hvcc/hvfctl-f71_pk08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk09-hvcc: golden/hvcc/hvfctl-f71_pk09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk10-hvcc: golden/hvcc/hvfctl-f71_pk10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk13-hvcc: golden/hvcc/hvfctl-f71_pk13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk14-hvcc: golden/hvcc/hvfctl-f71_pk14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk15-hvcc: golden/hvcc/hvfctl-f71_pk15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk17-hvcc: golden/hvcc/hvfctl-f71_pk17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk18-hvcc: golden/hvcc/hvfctl-f71_pk18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk19-hvcc: golden/hvcc/hvfctl-f71_pk19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk20-hvcc: golden/hvcc/hvfctl-f71_pk20.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk21-hvcc: golden/hvcc/hvfctl-f71_pk21.out
	exact $@ $^
	trace $@ $^

# `unpack` (batch 2's forms, f71_up*).
hvfctl-f71_up02-hvcc: golden/hvcc/hvfctl-f71_up02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up03-hvcc: golden/hvcc/hvfctl-f71_up03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up04-hvcc: golden/hvcc/hvfctl-f71_up04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up05-hvcc: golden/hvcc/hvfctl-f71_up05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up06-hvcc: golden/hvcc/hvfctl-f71_up06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up07-hvcc: golden/hvcc/hvfctl-f71_up07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up08-hvcc: golden/hvcc/hvfctl-f71_up08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up09-hvcc: golden/hvcc/hvfctl-f71_up09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up10-hvcc: golden/hvcc/hvfctl-f71_up10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up11-hvcc: golden/hvcc/hvfctl-f71_up11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up12-hvcc: golden/hvcc/hvfctl-f71_up12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up13-hvcc: golden/hvcc/hvfctl-f71_up13.out
	exact $@ $^
	trace $@ $^

# `route` (batch 2's forms, f71_rt*).
hvfctl-f71_rt02-hvcc: golden/hvcc/hvfctl-f71_rt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt03-hvcc: golden/hvcc/hvfctl-f71_rt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt04-hvcc: golden/hvcc/hvfctl-f71_rt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt05-hvcc: golden/hvcc/hvfctl-f71_rt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt06-hvcc: golden/hvcc/hvfctl-f71_rt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt07-hvcc: golden/hvcc/hvfctl-f71_rt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt08-hvcc: golden/hvcc/hvfctl-f71_rt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt09-hvcc: golden/hvcc/hvfctl-f71_rt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt10-hvcc: golden/hvcc/hvfctl-f71_rt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt11-hvcc: golden/hvcc/hvfctl-f71_rt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt12-hvcc: golden/hvcc/hvfctl-f71_rt12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt14-hvcc: golden/hvcc/hvfctl-f71_rt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt15-hvcc: golden/hvcc/hvfctl-f71_rt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt17-hvcc: golden/hvcc/hvfctl-f71_rt17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt18-hvcc: golden/hvcc/hvfctl-f71_rt18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt19-hvcc: golden/hvcc/hvfctl-f71_rt19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt20-hvcc: golden/hvcc/hvfctl-f71_rt20.out
	exact $@ $^
	trace $@ $^

# `select` / `sel` (batch 2's forms, f71_se*).
hvfctl-f71_se02-hvcc: golden/hvcc/hvfctl-f71_se02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se03-hvcc: golden/hvcc/hvfctl-f71_se03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se04-hvcc: golden/hvcc/hvfctl-f71_se04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se05-hvcc: golden/hvcc/hvfctl-f71_se05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se06-hvcc: golden/hvcc/hvfctl-f71_se06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se07-hvcc: golden/hvcc/hvfctl-f71_se07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se08-hvcc: golden/hvcc/hvfctl-f71_se08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se09-hvcc: golden/hvcc/hvfctl-f71_se09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se10-hvcc: golden/hvcc/hvfctl-f71_se10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se11-hvcc: golden/hvcc/hvfctl-f71_se11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se14-hvcc: golden/hvcc/hvfctl-f71_se14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se15-hvcc: golden/hvcc/hvfctl-f71_se15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se16-hvcc: golden/hvcc/hvfctl-f71_se16.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se17-hvcc: golden/hvcc/hvfctl-f71_se17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se18-hvcc: golden/hvcc/hvfctl-f71_se18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se19-hvcc: golden/hvcc/hvfctl-f71_se19.out
	exact $@ $^
	trace $@ $^

# `trigger` / `t` (batch 2's forms, f71_tr*).
hvfctl-f71_tr01-hvcc: golden/hvcc/hvfctl-f71_tr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr02-hvcc: golden/hvcc/hvfctl-f71_tr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr03-hvcc: golden/hvcc/hvfctl-f71_tr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr04-hvcc: golden/hvcc/hvfctl-f71_tr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr05-hvcc: golden/hvcc/hvfctl-f71_tr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr09-hvcc: golden/hvcc/hvfctl-f71_tr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr10-hvcc: golden/hvcc/hvfctl-f71_tr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr14-hvcc: golden/hvcc/hvfctl-f71_tr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr15-hvcc: golden/hvcc/hvfctl-f71_tr15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr17-hvcc: golden/hvcc/hvfctl-f71_tr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr18-hvcc: golden/hvcc/hvfctl-f71_tr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr19-hvcc: golden/hvcc/hvfctl-f71_tr19.out
	exact $@ $^
	trace $@ $^

# `moses` (batch 2's forms, f71_mo*).
hvfctl-f71_mo01-hvcc: golden/hvcc/hvfctl-f71_mo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo02-hvcc: golden/hvcc/hvfctl-f71_mo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo03-hvcc: golden/hvcc/hvfctl-f71_mo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo04-hvcc: golden/hvcc/hvfctl-f71_mo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo05-hvcc: golden/hvcc/hvfctl-f71_mo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo06-hvcc: golden/hvcc/hvfctl-f71_mo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo07-hvcc: golden/hvcc/hvfctl-f71_mo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo08-hvcc: golden/hvcc/hvfctl-f71_mo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo10-hvcc: golden/hvcc/hvfctl-f71_mo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo11-hvcc: golden/hvcc/hvfctl-f71_mo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo12-hvcc: golden/hvcc/hvfctl-f71_mo12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo14-hvcc: golden/hvcc/hvfctl-f71_mo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo15-hvcc: golden/hvcc/hvfctl-f71_mo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo16-hvcc: golden/hvcc/hvfctl-f71_mo16.out
	exact $@ $^
	trace $@ $^

# `spigot` (batch 2's forms, f71_sp*).
hvfctl-f71_sp01-hvcc: golden/hvcc/hvfctl-f71_sp01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp02-hvcc: golden/hvcc/hvfctl-f71_sp02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp03-hvcc: golden/hvcc/hvfctl-f71_sp03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp04-hvcc: golden/hvcc/hvfctl-f71_sp04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp05-hvcc: golden/hvcc/hvfctl-f71_sp05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp06-hvcc: golden/hvcc/hvfctl-f71_sp06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp07-hvcc: golden/hvcc/hvfctl-f71_sp07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp08-hvcc: golden/hvcc/hvfctl-f71_sp08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp09-hvcc: golden/hvcc/hvfctl-f71_sp09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp10-hvcc: golden/hvcc/hvfctl-f71_sp10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp12-hvcc: golden/hvcc/hvfctl-f71_sp12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp13-hvcc: golden/hvcc/hvfctl-f71_sp13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp14-hvcc: golden/hvcc/hvfctl-f71_sp14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp15-hvcc: golden/hvcc/hvfctl-f71_sp15.out
	exact $@ $^
	trace $@ $^

# Control `line` (batch 2's forms, f71_ln*).
hvfctl-f71_ln01-hvcc: golden/hvcc/hvfctl-f71_ln01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln02-hvcc: golden/hvcc/hvfctl-f71_ln02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln03-hvcc: golden/hvcc/hvfctl-f71_ln03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln04-hvcc: golden/hvcc/hvfctl-f71_ln04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln05-hvcc: golden/hvcc/hvfctl-f71_ln05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln06-hvcc: golden/hvcc/hvfctl-f71_ln06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln07-hvcc: golden/hvcc/hvfctl-f71_ln07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln08-hvcc: golden/hvcc/hvfctl-f71_ln08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln09-hvcc: golden/hvcc/hvfctl-f71_ln09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln10-hvcc: golden/hvcc/hvfctl-f71_ln10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln11-hvcc: golden/hvcc/hvfctl-f71_ln11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln12-hvcc: golden/hvcc/hvfctl-f71_ln12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln13-hvcc: golden/hvcc/hvfctl-f71_ln13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln14-hvcc: golden/hvcc/hvfctl-f71_ln14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln15-hvcc: golden/hvcc/hvfctl-f71_ln15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln16-hvcc: golden/hvcc/hvfctl-f71_ln16.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln17-hvcc: golden/hvcc/hvfctl-f71_ln17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln18-hvcc: golden/hvcc/hvfctl-f71_ln18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln19-hvcc: golden/hvcc/hvfctl-f71_ln19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln20-hvcc: golden/hvcc/hvfctl-f71_ln20.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln21-hvcc: golden/hvcc/hvfctl-f71_ln21.out
	exact $@ $^
	trace $@ $^

# `int` / `i` (batch 3's forms, f72_in*).
hvfctl-f72_in01-hvcc: golden/hvcc/hvfctl-f72_in01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in02-hvcc: golden/hvcc/hvfctl-f72_in02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in03-hvcc: golden/hvcc/hvfctl-f72_in03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in04-hvcc: golden/hvcc/hvfctl-f72_in04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in05-hvcc: golden/hvcc/hvfctl-f72_in05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in06-hvcc: golden/hvcc/hvfctl-f72_in06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in07-hvcc: golden/hvcc/hvfctl-f72_in07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in08-hvcc: golden/hvcc/hvfctl-f72_in08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in09-hvcc: golden/hvcc/hvfctl-f72_in09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in11-hvcc: golden/hvcc/hvfctl-f72_in11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in12-hvcc: golden/hvcc/hvfctl-f72_in12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in15-hvcc: golden/hvcc/hvfctl-f72_in15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in16-hvcc: golden/hvcc/hvfctl-f72_in16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in18-hvcc: golden/hvcc/hvfctl-f72_in18.out
	exact $@ $^
	trace $@ $^

# `change` (batch 3's forms, f72_ch*).
hvfctl-f72_ch01-hvcc: golden/hvcc/hvfctl-f72_ch01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch02-hvcc: golden/hvcc/hvfctl-f72_ch02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch03-hvcc: golden/hvcc/hvfctl-f72_ch03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch04-hvcc: golden/hvcc/hvfctl-f72_ch04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch05-hvcc: golden/hvcc/hvfctl-f72_ch05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch06-hvcc: golden/hvcc/hvfctl-f72_ch06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch07-hvcc: golden/hvcc/hvfctl-f72_ch07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch08-hvcc: golden/hvcc/hvfctl-f72_ch08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch09-hvcc: golden/hvcc/hvfctl-f72_ch09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch10-hvcc: golden/hvcc/hvfctl-f72_ch10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch11-hvcc: golden/hvcc/hvfctl-f72_ch11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch14-hvcc: golden/hvcc/hvfctl-f72_ch14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch15-hvcc: golden/hvcc/hvfctl-f72_ch15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch16-hvcc: golden/hvcc/hvfctl-f72_ch16.out
	exact $@ $^
	trace $@ $^

# `swap` (batch 3's forms, f72_sw*).
hvfctl-f72_sw01-hvcc: golden/hvcc/hvfctl-f72_sw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw02-hvcc: golden/hvcc/hvfctl-f72_sw02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw03-hvcc: golden/hvcc/hvfctl-f72_sw03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw04-hvcc: golden/hvcc/hvfctl-f72_sw04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw05-hvcc: golden/hvcc/hvfctl-f72_sw05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw06-hvcc: golden/hvcc/hvfctl-f72_sw06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw07-hvcc: golden/hvcc/hvfctl-f72_sw07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw08-hvcc: golden/hvcc/hvfctl-f72_sw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw10-hvcc: golden/hvcc/hvfctl-f72_sw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw13-hvcc: golden/hvcc/hvfctl-f72_sw13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw14-hvcc: golden/hvcc/hvfctl-f72_sw14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw15-hvcc: golden/hvcc/hvfctl-f72_sw15.out
	exact $@ $^
	trace $@ $^

# Control `clip` (batch 3's forms, f72_cl*).
hvfctl-f72_cl01-hvcc: golden/hvcc/hvfctl-f72_cl01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl02-hvcc: golden/hvcc/hvfctl-f72_cl02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl03-hvcc: golden/hvcc/hvfctl-f72_cl03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl04-hvcc: golden/hvcc/hvfctl-f72_cl04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl05-hvcc: golden/hvcc/hvfctl-f72_cl05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl06-hvcc: golden/hvcc/hvfctl-f72_cl06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl07-hvcc: golden/hvcc/hvfctl-f72_cl07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl08-hvcc: golden/hvcc/hvfctl-f72_cl08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl09-hvcc: golden/hvcc/hvfctl-f72_cl09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl10-hvcc: golden/hvcc/hvfctl-f72_cl10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl11-hvcc: golden/hvcc/hvfctl-f72_cl11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl12-hvcc: golden/hvcc/hvfctl-f72_cl12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl15-hvcc: golden/hvcc/hvfctl-f72_cl15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl16-hvcc: golden/hvcc/hvfctl-f72_cl16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl17-hvcc: golden/hvcc/hvfctl-f72_cl17.out
	exact $@ $^
	trace $@ $^

# `pipe` (batch 3's forms, f72_pi*).
hvfctl-f72_pi01-hvcc: golden/hvcc/hvfctl-f72_pi01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi02-hvcc: golden/hvcc/hvfctl-f72_pi02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi03-hvcc: golden/hvcc/hvfctl-f72_pi03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi04-hvcc: golden/hvcc/hvfctl-f72_pi04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi05-hvcc: golden/hvcc/hvfctl-f72_pi05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi06-hvcc: golden/hvcc/hvfctl-f72_pi06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi07-hvcc: golden/hvcc/hvfctl-f72_pi07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi08-hvcc: golden/hvcc/hvfctl-f72_pi08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi09-hvcc: golden/hvcc/hvfctl-f72_pi09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi10-hvcc: golden/hvcc/hvfctl-f72_pi10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi11-hvcc: golden/hvcc/hvfctl-f72_pi11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi13-hvcc: golden/hvcc/hvfctl-f72_pi13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi15-hvcc: golden/hvcc/hvfctl-f72_pi15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi16-hvcc: golden/hvcc/hvfctl-f72_pi16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi17-hvcc: golden/hvcc/hvfctl-f72_pi17.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi19-hvcc: golden/hvcc/hvfctl-f72_pi19.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi21-hvcc: golden/hvcc/hvfctl-f72_pi21.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi22-hvcc: golden/hvcc/hvfctl-f72_pi22.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi23-hvcc: golden/hvcc/hvfctl-f72_pi23.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi24-hvcc: golden/hvcc/hvfctl-f72_pi24.out
	exact $@ $^
	trace $@ $^

# `timer` (batch 3's forms, f72_tm*).
hvfctl-f72_tm01-hvcc: golden/hvcc/hvfctl-f72_tm01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm02-hvcc: golden/hvcc/hvfctl-f72_tm02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm03-hvcc: golden/hvcc/hvfctl-f72_tm03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm04-hvcc: golden/hvcc/hvfctl-f72_tm04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm05-hvcc: golden/hvcc/hvfctl-f72_tm05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm06-hvcc: golden/hvcc/hvfctl-f72_tm06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm07-hvcc: golden/hvcc/hvfctl-f72_tm07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm08-hvcc: golden/hvcc/hvfctl-f72_tm08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm09-hvcc: golden/hvcc/hvfctl-f72_tm09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm10-hvcc: golden/hvcc/hvfctl-f72_tm10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm12-hvcc: golden/hvcc/hvfctl-f72_tm12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm13-hvcc: golden/hvcc/hvfctl-f72_tm13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm14-hvcc: golden/hvcc/hvfctl-f72_tm14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm15-hvcc: golden/hvcc/hvfctl-f72_tm15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm16-hvcc: golden/hvcc/hvfctl-f72_tm16.out
	exact $@ $^
	trace $@ $^

# `random` (batch 4's forms, f73_rn*).
hvfctl-f73_rn03-hvcc: golden/hvcc/hvfctl-f73_rn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn04-hvcc: golden/hvcc/hvfctl-f73_rn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn07-hvcc: golden/hvcc/hvfctl-f73_rn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn08-hvcc: golden/hvcc/hvfctl-f73_rn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn09-hvcc: golden/hvcc/hvfctl-f73_rn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn10-hvcc: golden/hvcc/hvfctl-f73_rn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn11-hvcc: golden/hvcc/hvfctl-f73_rn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn12-hvcc: golden/hvcc/hvfctl-f73_rn12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn13-hvcc: golden/hvcc/hvfctl-f73_rn13.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn14-hvcc: golden/hvcc/hvfctl-f73_rn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn15-hvcc: golden/hvcc/hvfctl-f73_rn15.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn16-hvcc: golden/hvcc/hvfctl-f73_rn16.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn17-hvcc: golden/hvcc/hvfctl-f73_rn17.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn21-hvcc: golden/hvcc/hvfctl-f73_rn21.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn22-hvcc: golden/hvcc/hvfctl-f73_rn22.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn23-hvcc: golden/hvcc/hvfctl-f73_rn23.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn24-hvcc: golden/hvcc/hvfctl-f73_rn24.out
	exact $@ $^
	trace $@ $^

# `send` / `s` and `receive` / `r` (batch 4's forms, f73_sr*).
hvfctl-f73_sr01-hvcc: golden/hvcc/hvfctl-f73_sr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr02-hvcc: golden/hvcc/hvfctl-f73_sr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr03-hvcc: golden/hvcc/hvfctl-f73_sr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr04-hvcc: golden/hvcc/hvfctl-f73_sr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr05-hvcc: golden/hvcc/hvfctl-f73_sr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr06-hvcc: golden/hvcc/hvfctl-f73_sr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr07-hvcc: golden/hvcc/hvfctl-f73_sr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr09-hvcc: golden/hvcc/hvfctl-f73_sr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr10-hvcc: golden/hvcc/hvfctl-f73_sr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr11-hvcc: golden/hvcc/hvfctl-f73_sr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr12-hvcc: golden/hvcc/hvfctl-f73_sr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr14-hvcc: golden/hvcc/hvfctl-f73_sr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr17-hvcc: golden/hvcc/hvfctl-f73_sr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr18-hvcc: golden/hvcc/hvfctl-f73_sr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr19-hvcc: golden/hvcc/hvfctl-f73_sr19.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr25-hvcc: golden/hvcc/hvfctl-f73_sr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr20-hvcc: golden/hvcc/hvfctl-f73_sr20.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr24-hvcc: golden/hvcc/hvfctl-f73_sr24.out
	exact $@ $^
	trace $@ $^

# `symbol` (batch 4's forms, f73_sy*).
hvfctl-f73_sy01-hvcc: golden/hvcc/hvfctl-f73_sy01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy04-hvcc: golden/hvcc/hvfctl-f73_sy04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy05-hvcc: golden/hvcc/hvfctl-f73_sy05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy10-hvcc: golden/hvcc/hvfctl-f73_sy10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy13-hvcc: golden/hvcc/hvfctl-f73_sy13.out
	exact $@ $^
	trace $@ $^

# `bang` / `b` (batch 4's forms, f73_bg*).
hvfctl-f73_bg01-hvcc: golden/hvcc/hvfctl-f73_bg01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg02-hvcc: golden/hvcc/hvfctl-f73_bg02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg03-hvcc: golden/hvcc/hvfctl-f73_bg03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg04-hvcc: golden/hvcc/hvfctl-f73_bg04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg05-hvcc: golden/hvcc/hvfctl-f73_bg05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg06-hvcc: golden/hvcc/hvfctl-f73_bg06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg07-hvcc: golden/hvcc/hvfctl-f73_bg07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg08-hvcc: golden/hvcc/hvfctl-f73_bg08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg09-hvcc: golden/hvcc/hvfctl-f73_bg09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg10-hvcc: golden/hvcc/hvfctl-f73_bg10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg11-hvcc: golden/hvcc/hvfctl-f73_bg11.out
	exact $@ $^
	trace $@ $^

# `print` (batch 4's forms, f73_pr*).
hvfctl-f73_pr01-hvcc: golden/hvcc/hvfctl-f73_pr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr02-hvcc: golden/hvcc/hvfctl-f73_pr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr03-hvcc: golden/hvcc/hvfctl-f73_pr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr04-hvcc: golden/hvcc/hvfctl-f73_pr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr05-hvcc: golden/hvcc/hvfctl-f73_pr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr06-hvcc: golden/hvcc/hvfctl-f73_pr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr07-hvcc: golden/hvcc/hvfctl-f73_pr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr08-hvcc: golden/hvcc/hvfctl-f73_pr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr09-hvcc: golden/hvcc/hvfctl-f73_pr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr10-hvcc: golden/hvcc/hvfctl-f73_pr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr11-hvcc: golden/hvcc/hvfctl-f73_pr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr12-hvcc: golden/hvcc/hvfctl-f73_pr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr14-hvcc: golden/hvcc/hvfctl-f73_pr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr15-hvcc: golden/hvcc/hvfctl-f73_pr15.out
	exact $@ $^
	trace $@ $^

# Control `mtof` (batch 4's forms, f73_mt*).
hvfctl-f73_mt01-hvcc: golden/hvcc/hvfctl-f73_mt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt02-hvcc: golden/hvcc/hvfctl-f73_mt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt03-hvcc: golden/hvcc/hvfctl-f73_mt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt04-hvcc: golden/hvcc/hvfctl-f73_mt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt05-hvcc: golden/hvcc/hvfctl-f73_mt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt06-hvcc: golden/hvcc/hvfctl-f73_mt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt07-hvcc: golden/hvcc/hvfctl-f73_mt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt08-hvcc: golden/hvcc/hvfctl-f73_mt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt09-hvcc: golden/hvcc/hvfctl-f73_mt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt10-hvcc: golden/hvcc/hvfctl-f73_mt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt11-hvcc: golden/hvcc/hvfctl-f73_mt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt13-hvcc: golden/hvcc/hvfctl-f73_mt13.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt14-hvcc: golden/hvcc/hvfctl-f73_mt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt15-hvcc: golden/hvcc/hvfctl-f73_mt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt16-hvcc: golden/hvcc/hvfctl-f73_mt16.out
	exact $@ $^
	trace $@ $^

# Control `+` (batch 5's forms, f74_pl*).
hvfctl-f74_pl01-hvcc: golden/hvcc/hvfctl-f74_pl01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl02-hvcc: golden/hvcc/hvfctl-f74_pl02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl03-hvcc: golden/hvcc/hvfctl-f74_pl03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl04-hvcc: golden/hvcc/hvfctl-f74_pl04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl05-hvcc: golden/hvcc/hvfctl-f74_pl05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl06-hvcc: golden/hvcc/hvfctl-f74_pl06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl07-hvcc: golden/hvcc/hvfctl-f74_pl07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl08-hvcc: golden/hvcc/hvfctl-f74_pl08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl09-hvcc: golden/hvcc/hvfctl-f74_pl09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl10-hvcc: golden/hvcc/hvfctl-f74_pl10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl11-hvcc: golden/hvcc/hvfctl-f74_pl11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl14-hvcc: golden/hvcc/hvfctl-f74_pl14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl15-hvcc: golden/hvcc/hvfctl-f74_pl15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl16-hvcc: golden/hvcc/hvfctl-f74_pl16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl17-hvcc: golden/hvcc/hvfctl-f74_pl17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl18-hvcc: golden/hvcc/hvfctl-f74_pl18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl19-hvcc: golden/hvcc/hvfctl-f74_pl19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl20-hvcc: golden/hvcc/hvfctl-f74_pl20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl21-hvcc: golden/hvcc/hvfctl-f74_pl21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl22-hvcc: golden/hvcc/hvfctl-f74_pl22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl25-hvcc: golden/hvcc/hvfctl-f74_pl25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl26-hvcc: golden/hvcc/hvfctl-f74_pl26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl27-hvcc: golden/hvcc/hvfctl-f74_pl27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl28-hvcc: golden/hvcc/hvfctl-f74_pl28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl29-hvcc: golden/hvcc/hvfctl-f74_pl29.out
	exact $@ $^
	trace $@ $^

# Control `-` (batch 5's forms, f74_mi*).
hvfctl-f74_mi01-hvcc: golden/hvcc/hvfctl-f74_mi01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi02-hvcc: golden/hvcc/hvfctl-f74_mi02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi03-hvcc: golden/hvcc/hvfctl-f74_mi03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi04-hvcc: golden/hvcc/hvfctl-f74_mi04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi05-hvcc: golden/hvcc/hvfctl-f74_mi05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi06-hvcc: golden/hvcc/hvfctl-f74_mi06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi07-hvcc: golden/hvcc/hvfctl-f74_mi07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi08-hvcc: golden/hvcc/hvfctl-f74_mi08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi09-hvcc: golden/hvcc/hvfctl-f74_mi09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi10-hvcc: golden/hvcc/hvfctl-f74_mi10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi11-hvcc: golden/hvcc/hvfctl-f74_mi11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi14-hvcc: golden/hvcc/hvfctl-f74_mi14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi15-hvcc: golden/hvcc/hvfctl-f74_mi15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi16-hvcc: golden/hvcc/hvfctl-f74_mi16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi17-hvcc: golden/hvcc/hvfctl-f74_mi17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi18-hvcc: golden/hvcc/hvfctl-f74_mi18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi19-hvcc: golden/hvcc/hvfctl-f74_mi19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi20-hvcc: golden/hvcc/hvfctl-f74_mi20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi21-hvcc: golden/hvcc/hvfctl-f74_mi21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi22-hvcc: golden/hvcc/hvfctl-f74_mi22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi23-hvcc: golden/hvcc/hvfctl-f74_mi23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi25-hvcc: golden/hvcc/hvfctl-f74_mi25.out
	exact $@ $^
	trace $@ $^

# Control `*` (batch 5's forms, f74_ti*).
hvfctl-f74_ti01-hvcc: golden/hvcc/hvfctl-f74_ti01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti02-hvcc: golden/hvcc/hvfctl-f74_ti02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti03-hvcc: golden/hvcc/hvfctl-f74_ti03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti04-hvcc: golden/hvcc/hvfctl-f74_ti04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti05-hvcc: golden/hvcc/hvfctl-f74_ti05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti06-hvcc: golden/hvcc/hvfctl-f74_ti06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti07-hvcc: golden/hvcc/hvfctl-f74_ti07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti08-hvcc: golden/hvcc/hvfctl-f74_ti08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti09-hvcc: golden/hvcc/hvfctl-f74_ti09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti10-hvcc: golden/hvcc/hvfctl-f74_ti10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti11-hvcc: golden/hvcc/hvfctl-f74_ti11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti14-hvcc: golden/hvcc/hvfctl-f74_ti14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti15-hvcc: golden/hvcc/hvfctl-f74_ti15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti16-hvcc: golden/hvcc/hvfctl-f74_ti16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti17-hvcc: golden/hvcc/hvfctl-f74_ti17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti18-hvcc: golden/hvcc/hvfctl-f74_ti18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti19-hvcc: golden/hvcc/hvfctl-f74_ti19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti20-hvcc: golden/hvcc/hvfctl-f74_ti20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti21-hvcc: golden/hvcc/hvfctl-f74_ti21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti22-hvcc: golden/hvcc/hvfctl-f74_ti22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti23-hvcc: golden/hvcc/hvfctl-f74_ti23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti24-hvcc: golden/hvcc/hvfctl-f74_ti24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti25-hvcc: golden/hvcc/hvfctl-f74_ti25.out
	exact $@ $^
	trace $@ $^

# Control `/` (batch 5's forms, f74_ov*).
hvfctl-f74_ov01-hvcc: golden/hvcc/hvfctl-f74_ov01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov02-hvcc: golden/hvcc/hvfctl-f74_ov02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov03-hvcc: golden/hvcc/hvfctl-f74_ov03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov04-hvcc: golden/hvcc/hvfctl-f74_ov04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov05-hvcc: golden/hvcc/hvfctl-f74_ov05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov06-hvcc: golden/hvcc/hvfctl-f74_ov06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov07-hvcc: golden/hvcc/hvfctl-f74_ov07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov08-hvcc: golden/hvcc/hvfctl-f74_ov08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov09-hvcc: golden/hvcc/hvfctl-f74_ov09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov10-hvcc: golden/hvcc/hvfctl-f74_ov10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov11-hvcc: golden/hvcc/hvfctl-f74_ov11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov14-hvcc: golden/hvcc/hvfctl-f74_ov14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov15-hvcc: golden/hvcc/hvfctl-f74_ov15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov16-hvcc: golden/hvcc/hvfctl-f74_ov16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov17-hvcc: golden/hvcc/hvfctl-f74_ov17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov18-hvcc: golden/hvcc/hvfctl-f74_ov18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov19-hvcc: golden/hvcc/hvfctl-f74_ov19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov20-hvcc: golden/hvcc/hvfctl-f74_ov20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov21-hvcc: golden/hvcc/hvfctl-f74_ov21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov22-hvcc: golden/hvcc/hvfctl-f74_ov22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov23-hvcc: golden/hvcc/hvfctl-f74_ov23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov24-hvcc: golden/hvcc/hvfctl-f74_ov24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov25-hvcc: golden/hvcc/hvfctl-f74_ov25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov26-hvcc: golden/hvcc/hvfctl-f74_ov26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov27-hvcc: golden/hvcc/hvfctl-f74_ov27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov28-hvcc: golden/hvcc/hvfctl-f74_ov28.out
	exact $@ $^
	trace $@ $^

# Control `div` (batch 5's forms, f74_dv*).
hvfctl-f74_dv01-hvcc: golden/hvcc/hvfctl-f74_dv01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv02-hvcc: golden/hvcc/hvfctl-f74_dv02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv03-hvcc: golden/hvcc/hvfctl-f74_dv03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv04-hvcc: golden/hvcc/hvfctl-f74_dv04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv05-hvcc: golden/hvcc/hvfctl-f74_dv05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv06-hvcc: golden/hvcc/hvfctl-f74_dv06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv07-hvcc: golden/hvcc/hvfctl-f74_dv07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv08-hvcc: golden/hvcc/hvfctl-f74_dv08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv09-hvcc: golden/hvcc/hvfctl-f74_dv09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv10-hvcc: golden/hvcc/hvfctl-f74_dv10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv11-hvcc: golden/hvcc/hvfctl-f74_dv11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv14-hvcc: golden/hvcc/hvfctl-f74_dv14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv15-hvcc: golden/hvcc/hvfctl-f74_dv15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv16-hvcc: golden/hvcc/hvfctl-f74_dv16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv17-hvcc: golden/hvcc/hvfctl-f74_dv17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv18-hvcc: golden/hvcc/hvfctl-f74_dv18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv19-hvcc: golden/hvcc/hvfctl-f74_dv19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv20-hvcc: golden/hvcc/hvfctl-f74_dv20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv21-hvcc: golden/hvcc/hvfctl-f74_dv21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv22-hvcc: golden/hvcc/hvfctl-f74_dv22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv23-hvcc: golden/hvcc/hvfctl-f74_dv23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv24-hvcc: golden/hvcc/hvfctl-f74_dv24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv25-hvcc: golden/hvcc/hvfctl-f74_dv25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv26-hvcc: golden/hvcc/hvfctl-f74_dv26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv27-hvcc: golden/hvcc/hvfctl-f74_dv27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv28-hvcc: golden/hvcc/hvfctl-f74_dv28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv29-hvcc: golden/hvcc/hvfctl-f74_dv29.out
	exact $@ $^
	trace $@ $^

# Control `mod` (batch 5's forms, f74_mo*).
hvfctl-f74_mo01-hvcc: golden/hvcc/hvfctl-f74_mo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo02-hvcc: golden/hvcc/hvfctl-f74_mo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo03-hvcc: golden/hvcc/hvfctl-f74_mo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo04-hvcc: golden/hvcc/hvfctl-f74_mo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo05-hvcc: golden/hvcc/hvfctl-f74_mo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo06-hvcc: golden/hvcc/hvfctl-f74_mo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo07-hvcc: golden/hvcc/hvfctl-f74_mo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo08-hvcc: golden/hvcc/hvfctl-f74_mo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo09-hvcc: golden/hvcc/hvfctl-f74_mo09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo10-hvcc: golden/hvcc/hvfctl-f74_mo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo11-hvcc: golden/hvcc/hvfctl-f74_mo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo14-hvcc: golden/hvcc/hvfctl-f74_mo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo15-hvcc: golden/hvcc/hvfctl-f74_mo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo16-hvcc: golden/hvcc/hvfctl-f74_mo16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo17-hvcc: golden/hvcc/hvfctl-f74_mo17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo18-hvcc: golden/hvcc/hvfctl-f74_mo18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo19-hvcc: golden/hvcc/hvfctl-f74_mo19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo20-hvcc: golden/hvcc/hvfctl-f74_mo20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo21-hvcc: golden/hvcc/hvfctl-f74_mo21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo22-hvcc: golden/hvcc/hvfctl-f74_mo22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo23-hvcc: golden/hvcc/hvfctl-f74_mo23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo24-hvcc: golden/hvcc/hvfctl-f74_mo24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo25-hvcc: golden/hvcc/hvfctl-f74_mo25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo26-hvcc: golden/hvcc/hvfctl-f74_mo26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo27-hvcc: golden/hvcc/hvfctl-f74_mo27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo28-hvcc: golden/hvcc/hvfctl-f74_mo28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo29-hvcc: golden/hvcc/hvfctl-f74_mo29.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo31-hvcc: golden/hvcc/hvfctl-f74_mo31.out
	exact $@ $^
	trace $@ $^

# Control `%` (batch 5's forms, f74_pc*).
hvfctl-f74_pc01-hvcc: golden/hvcc/hvfctl-f74_pc01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc02-hvcc: golden/hvcc/hvfctl-f74_pc02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc03-hvcc: golden/hvcc/hvfctl-f74_pc03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc04-hvcc: golden/hvcc/hvfctl-f74_pc04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc05-hvcc: golden/hvcc/hvfctl-f74_pc05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc06-hvcc: golden/hvcc/hvfctl-f74_pc06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc07-hvcc: golden/hvcc/hvfctl-f74_pc07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc08-hvcc: golden/hvcc/hvfctl-f74_pc08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc09-hvcc: golden/hvcc/hvfctl-f74_pc09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc10-hvcc: golden/hvcc/hvfctl-f74_pc10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc11-hvcc: golden/hvcc/hvfctl-f74_pc11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc14-hvcc: golden/hvcc/hvfctl-f74_pc14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc15-hvcc: golden/hvcc/hvfctl-f74_pc15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc16-hvcc: golden/hvcc/hvfctl-f74_pc16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc17-hvcc: golden/hvcc/hvfctl-f74_pc17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc18-hvcc: golden/hvcc/hvfctl-f74_pc18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc19-hvcc: golden/hvcc/hvfctl-f74_pc19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc20-hvcc: golden/hvcc/hvfctl-f74_pc20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc21-hvcc: golden/hvcc/hvfctl-f74_pc21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc22-hvcc: golden/hvcc/hvfctl-f74_pc22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc23-hvcc: golden/hvcc/hvfctl-f74_pc23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc24-hvcc: golden/hvcc/hvfctl-f74_pc24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc25-hvcc: golden/hvcc/hvfctl-f74_pc25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc26-hvcc: golden/hvcc/hvfctl-f74_pc26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc27-hvcc: golden/hvcc/hvfctl-f74_pc27.out
	exact $@ $^
	trace $@ $^

# Control `pow` (batch 5's forms, f74_pw*).
hvfctl-f74_pw01-hvcc: golden/hvcc/hvfctl-f74_pw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw02-hvcc: golden/hvcc/hvfctl-f74_pw02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw03-hvcc: golden/hvcc/hvfctl-f74_pw03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw04-hvcc: golden/hvcc/hvfctl-f74_pw04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw05-hvcc: golden/hvcc/hvfctl-f74_pw05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw06-hvcc: golden/hvcc/hvfctl-f74_pw06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw07-hvcc: golden/hvcc/hvfctl-f74_pw07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw08-hvcc: golden/hvcc/hvfctl-f74_pw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw09-hvcc: golden/hvcc/hvfctl-f74_pw09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw10-hvcc: golden/hvcc/hvfctl-f74_pw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw11-hvcc: golden/hvcc/hvfctl-f74_pw11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw14-hvcc: golden/hvcc/hvfctl-f74_pw14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw15-hvcc: golden/hvcc/hvfctl-f74_pw15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw16-hvcc: golden/hvcc/hvfctl-f74_pw16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw17-hvcc: golden/hvcc/hvfctl-f74_pw17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw18-hvcc: golden/hvcc/hvfctl-f74_pw18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw19-hvcc: golden/hvcc/hvfctl-f74_pw19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw20-hvcc: golden/hvcc/hvfctl-f74_pw20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw21-hvcc: golden/hvcc/hvfctl-f74_pw21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw22-hvcc: golden/hvcc/hvfctl-f74_pw22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw23-hvcc: golden/hvcc/hvfctl-f74_pw23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw24-hvcc: golden/hvcc/hvfctl-f74_pw24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw25-hvcc: golden/hvcc/hvfctl-f74_pw25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw26-hvcc: golden/hvcc/hvfctl-f74_pw26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw27-hvcc: golden/hvcc/hvfctl-f74_pw27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw28-hvcc: golden/hvcc/hvfctl-f74_pw28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw29-hvcc: golden/hvcc/hvfctl-f74_pw29.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw30-hvcc: golden/hvcc/hvfctl-f74_pw30.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw31-hvcc: golden/hvcc/hvfctl-f74_pw31.out
	exact $@ $^
	trace $@ $^
