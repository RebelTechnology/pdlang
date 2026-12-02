# pdlang's hvcc-mode signal probes of the form inventory (harness/forms/probes/, and the probes of its follow-up
# lists in harness/testdata/<topic>/): the sig leg of the forms gate (harness/forms/gate.py, harness/sweep.py), list
# by list as it moves here. Each patch is a verbatim copy of such a probe (an abstraction it loads beside it under
# its own name), which harness/irdiff_mode.sh and unit tests still read, judged against mainline hvcc's own C (the hvcc
# goldens, golden/hvcc/; tests/README.md): its audio `exact`, its trace line-exact, and `fma`, the fused
# multiply-add and fast-math bars the leg held (tests/README.md "The forms sig leg in the suite"), each also on
# wasm32 and thumbv7em (the derived rows: `fma` reads each target's own IR, and on thumbv7em its object).

# `osc~`, `phasor~`, `*~`, `+~`, `lop~`, `line~` (batch 1's forms, f70_*).
hvfsig-f70_osc01-hvcc: golden/hvcc/hvfsig-f70_osc01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc02-hvcc: golden/hvcc/hvfsig-f70_osc02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc03-hvcc: golden/hvcc/hvfsig-f70_osc03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc04-hvcc: golden/hvcc/hvfsig-f70_osc04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc05-hvcc: golden/hvcc/hvfsig-f70_osc05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc07-hvcc: golden/hvcc/hvfsig-f70_osc07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc08-hvcc: golden/hvcc/hvfsig-f70_osc08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc09-hvcc: golden/hvcc/hvfsig-f70_osc09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc10-hvcc: golden/hvcc/hvfsig-f70_osc10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc11-hvcc: golden/hvcc/hvfsig-f70_osc11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc12-hvcc: golden/hvcc/hvfsig-f70_osc12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc16-hvcc: golden/hvcc/hvfsig-f70_osc16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_osc17-hvcc: golden/hvcc/hvfsig-f70_osc17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs01-hvcc: golden/hvcc/hvfsig-f70_phs01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs02-hvcc: golden/hvcc/hvfsig-f70_phs02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs03-hvcc: golden/hvcc/hvfsig-f70_phs03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs04-hvcc: golden/hvcc/hvfsig-f70_phs04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs05-hvcc: golden/hvcc/hvfsig-f70_phs05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs07-hvcc: golden/hvcc/hvfsig-f70_phs07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs08-hvcc: golden/hvcc/hvfsig-f70_phs08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs09-hvcc: golden/hvcc/hvfsig-f70_phs09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs10-hvcc: golden/hvcc/hvfsig-f70_phs10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs11-hvcc: golden/hvcc/hvfsig-f70_phs11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs12-hvcc: golden/hvcc/hvfsig-f70_phs12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs16-hvcc: golden/hvcc/hvfsig-f70_phs16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_phs17-hvcc: golden/hvcc/hvfsig-f70_phs17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul01-hvcc: golden/hvcc/hvfsig-f70_mul01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul02-hvcc: golden/hvcc/hvfsig-f70_mul02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul03-hvcc: golden/hvcc/hvfsig-f70_mul03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul05-hvcc: golden/hvcc/hvfsig-f70_mul05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul06-hvcc: golden/hvcc/hvfsig-f70_mul06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul08-hvcc: golden/hvcc/hvfsig-f70_mul08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul09-hvcc: golden/hvcc/hvfsig-f70_mul09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul10-hvcc: golden/hvcc/hvfsig-f70_mul10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul11-hvcc: golden/hvcc/hvfsig-f70_mul11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul12-hvcc: golden/hvcc/hvfsig-f70_mul12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul17-hvcc: golden/hvcc/hvfsig-f70_mul17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul18-hvcc: golden/hvcc/hvfsig-f70_mul18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul19-hvcc: golden/hvcc/hvfsig-f70_mul19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add01-hvcc: golden/hvcc/hvfsig-f70_add01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add02-hvcc: golden/hvcc/hvfsig-f70_add02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add03-hvcc: golden/hvcc/hvfsig-f70_add03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add04-hvcc: golden/hvcc/hvfsig-f70_add04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add05-hvcc: golden/hvcc/hvfsig-f70_add05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add06-hvcc: golden/hvcc/hvfsig-f70_add06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add08-hvcc: golden/hvcc/hvfsig-f70_add08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add09-hvcc: golden/hvcc/hvfsig-f70_add09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add10-hvcc: golden/hvcc/hvfsig-f70_add10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add12-hvcc: golden/hvcc/hvfsig-f70_add12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add17-hvcc: golden/hvcc/hvfsig-f70_add17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add18-hvcc: golden/hvcc/hvfsig-f70_add18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add19-hvcc: golden/hvcc/hvfsig-f70_add19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop01-hvcc: golden/hvcc/hvfsig-f70_lop01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop02-hvcc: golden/hvcc/hvfsig-f70_lop02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop03-hvcc: golden/hvcc/hvfsig-f70_lop03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop04-hvcc: golden/hvcc/hvfsig-f70_lop04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop12-hvcc: golden/hvcc/hvfsig-f70_lop12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_lop13-hvcc: golden/hvcc/hvfsig-f70_lop13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line01-hvcc: golden/hvcc/hvfsig-f70_line01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line02-hvcc: golden/hvcc/hvfsig-f70_line02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line03-hvcc: golden/hvcc/hvfsig-f70_line03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line04-hvcc: golden/hvcc/hvfsig-f70_line04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line05-hvcc: golden/hvcc/hvfsig-f70_line05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line06-hvcc: golden/hvcc/hvfsig-f70_line06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line07-hvcc: golden/hvcc/hvfsig-f70_line07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line08-hvcc: golden/hvcc/hvfsig-f70_line08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line09-hvcc: golden/hvcc/hvfsig-f70_line09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line10-hvcc: golden/hvcc/hvfsig-f70_line10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line11-hvcc: golden/hvcc/hvfsig-f70_line11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line12-hvcc: golden/hvcc/hvfsig-f70_line12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line14-hvcc: golden/hvcc/hvfsig-f70_line14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_line15-hvcc: golden/hvcc/hvfsig-f70_line15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `sig~` and `hip~` (batch 3's forms, f72_*).
hvfsig-f72_sg01-hvcc: golden/hvcc/hvfsig-f72_sg01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg02-hvcc: golden/hvcc/hvfsig-f72_sg02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg03-hvcc: golden/hvcc/hvfsig-f72_sg03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg04-hvcc: golden/hvcc/hvfsig-f72_sg04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg05-hvcc: golden/hvcc/hvfsig-f72_sg05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg06-hvcc: golden/hvcc/hvfsig-f72_sg06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg07-hvcc: golden/hvcc/hvfsig-f72_sg07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg10-hvcc: golden/hvcc/hvfsig-f72_sg10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg11-hvcc: golden/hvcc/hvfsig-f72_sg11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_sg13-hvcc: golden/hvcc/hvfsig-f72_sg13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp01-hvcc: golden/hvcc/hvfsig-f72_hp01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp02-hvcc: golden/hvcc/hvfsig-f72_hp02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp03-hvcc: golden/hvcc/hvfsig-f72_hp03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp04-hvcc: golden/hvcc/hvfsig-f72_hp04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp05-hvcc: golden/hvcc/hvfsig-f72_hp05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp13-hvcc: golden/hvcc/hvfsig-f72_hp13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f72_hp14-hvcc: golden/hvcc/hvfsig-f72_hp14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `noise~` (batch 4's forms, f73_*).
hvfsig-f73_nz01-hvcc: golden/hvcc/hvfsig-f73_nz01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f73_nz02-hvcc: golden/hvcc/hvfsig-f73_nz02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f73_nz08-hvcc: golden/hvcc/hvfsig-f73_nz08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f73_nz09-hvcc: golden/hvcc/hvfsig-f73_nz09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The signal arithmetic `-~`, `/~`, `max~`, `min~`, `clip~`, `wrap~`, `abs~`, `sqrt~` (batch 10's forms, f79_*).
hvfsig-f79_sb01-hvcc: golden/hvcc/hvfsig-f79_sb01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb02-hvcc: golden/hvcc/hvfsig-f79_sb02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb03-hvcc: golden/hvcc/hvfsig-f79_sb03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb04-hvcc: golden/hvcc/hvfsig-f79_sb04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb05-hvcc: golden/hvcc/hvfsig-f79_sb05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb07-hvcc: golden/hvcc/hvfsig-f79_sb07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb08-hvcc: golden/hvcc/hvfsig-f79_sb08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb09-hvcc: golden/hvcc/hvfsig-f79_sb09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb14-hvcc: golden/hvcc/hvfsig-f79_sb14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb15-hvcc: golden/hvcc/hvfsig-f79_sb15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb16-hvcc: golden/hvcc/hvfsig-f79_sb16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb19-hvcc: golden/hvcc/hvfsig-f79_sb19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb22-hvcc: golden/hvcc/hvfsig-f79_sb22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb23-hvcc: golden/hvcc/hvfsig-f79_sb23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb24-hvcc: golden/hvcc/hvfsig-f79_sb24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb25-hvcc: golden/hvcc/hvfsig-f79_sb25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb26-hvcc: golden/hvcc/hvfsig-f79_sb26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb27-hvcc: golden/hvcc/hvfsig-f79_sb27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb28-hvcc: golden/hvcc/hvfsig-f79_sb28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb31-hvcc: golden/hvcc/hvfsig-f79_sb31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb32-hvcc: golden/hvcc/hvfsig-f79_sb32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv01-hvcc: golden/hvcc/hvfsig-f79_dv01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv02-hvcc: golden/hvcc/hvfsig-f79_dv02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv04-hvcc: golden/hvcc/hvfsig-f79_dv04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv05-hvcc: golden/hvcc/hvfsig-f79_dv05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv07-hvcc: golden/hvcc/hvfsig-f79_dv07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv08-hvcc: golden/hvcc/hvfsig-f79_dv08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv09-hvcc: golden/hvcc/hvfsig-f79_dv09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv14-hvcc: golden/hvcc/hvfsig-f79_dv14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv15-hvcc: golden/hvcc/hvfsig-f79_dv15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv16-hvcc: golden/hvcc/hvfsig-f79_dv16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv19-hvcc: golden/hvcc/hvfsig-f79_dv19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv22-hvcc: golden/hvcc/hvfsig-f79_dv22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv23-hvcc: golden/hvcc/hvfsig-f79_dv23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv24-hvcc: golden/hvcc/hvfsig-f79_dv24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv25-hvcc: golden/hvcc/hvfsig-f79_dv25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv26-hvcc: golden/hvcc/hvfsig-f79_dv26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv27-hvcc: golden/hvcc/hvfsig-f79_dv27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv28-hvcc: golden/hvcc/hvfsig-f79_dv28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv31-hvcc: golden/hvcc/hvfsig-f79_dv31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv32-hvcc: golden/hvcc/hvfsig-f79_dv32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv33-hvcc: golden/hvcc/hvfsig-f79_dv33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv34-hvcc: golden/hvcc/hvfsig-f79_dv34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv35-hvcc: golden/hvcc/hvfsig-f79_dv35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv36-hvcc: golden/hvcc/hvfsig-f79_dv36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv37-hvcc: golden/hvcc/hvfsig-f79_dv37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv38-hvcc: golden/hvcc/hvfsig-f79_dv38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx01-hvcc: golden/hvcc/hvfsig-f79_mx01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx02-hvcc: golden/hvcc/hvfsig-f79_mx02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx04-hvcc: golden/hvcc/hvfsig-f79_mx04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx05-hvcc: golden/hvcc/hvfsig-f79_mx05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx07-hvcc: golden/hvcc/hvfsig-f79_mx07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx08-hvcc: golden/hvcc/hvfsig-f79_mx08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx09-hvcc: golden/hvcc/hvfsig-f79_mx09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx14-hvcc: golden/hvcc/hvfsig-f79_mx14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx15-hvcc: golden/hvcc/hvfsig-f79_mx15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx16-hvcc: golden/hvcc/hvfsig-f79_mx16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx19-hvcc: golden/hvcc/hvfsig-f79_mx19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx22-hvcc: golden/hvcc/hvfsig-f79_mx22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx23-hvcc: golden/hvcc/hvfsig-f79_mx23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx24-hvcc: golden/hvcc/hvfsig-f79_mx24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx25-hvcc: golden/hvcc/hvfsig-f79_mx25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx26-hvcc: golden/hvcc/hvfsig-f79_mx26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx27-hvcc: golden/hvcc/hvfsig-f79_mx27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx28-hvcc: golden/hvcc/hvfsig-f79_mx28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx31-hvcc: golden/hvcc/hvfsig-f79_mx31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx32-hvcc: golden/hvcc/hvfsig-f79_mx32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx33-hvcc: golden/hvcc/hvfsig-f79_mx33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx34-hvcc: golden/hvcc/hvfsig-f79_mx34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx35-hvcc: golden/hvcc/hvfsig-f79_mx35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn01-hvcc: golden/hvcc/hvfsig-f79_mn01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn02-hvcc: golden/hvcc/hvfsig-f79_mn02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn04-hvcc: golden/hvcc/hvfsig-f79_mn04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn05-hvcc: golden/hvcc/hvfsig-f79_mn05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn07-hvcc: golden/hvcc/hvfsig-f79_mn07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn08-hvcc: golden/hvcc/hvfsig-f79_mn08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn09-hvcc: golden/hvcc/hvfsig-f79_mn09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn14-hvcc: golden/hvcc/hvfsig-f79_mn14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn15-hvcc: golden/hvcc/hvfsig-f79_mn15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn16-hvcc: golden/hvcc/hvfsig-f79_mn16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn19-hvcc: golden/hvcc/hvfsig-f79_mn19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn22-hvcc: golden/hvcc/hvfsig-f79_mn22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn23-hvcc: golden/hvcc/hvfsig-f79_mn23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn24-hvcc: golden/hvcc/hvfsig-f79_mn24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn25-hvcc: golden/hvcc/hvfsig-f79_mn25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn26-hvcc: golden/hvcc/hvfsig-f79_mn26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn27-hvcc: golden/hvcc/hvfsig-f79_mn27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn28-hvcc: golden/hvcc/hvfsig-f79_mn28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn31-hvcc: golden/hvcc/hvfsig-f79_mn31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn32-hvcc: golden/hvcc/hvfsig-f79_mn32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn33-hvcc: golden/hvcc/hvfsig-f79_mn33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn34-hvcc: golden/hvcc/hvfsig-f79_mn34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn35-hvcc: golden/hvcc/hvfsig-f79_mn35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl01-hvcc: golden/hvcc/hvfsig-f79_cl01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl02-hvcc: golden/hvcc/hvfsig-f79_cl02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl03-hvcc: golden/hvcc/hvfsig-f79_cl03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl04-hvcc: golden/hvcc/hvfsig-f79_cl04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl05-hvcc: golden/hvcc/hvfsig-f79_cl05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl13-hvcc: golden/hvcc/hvfsig-f79_cl13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl18-hvcc: golden/hvcc/hvfsig-f79_cl18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl19-hvcc: golden/hvcc/hvfsig-f79_cl19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl20-hvcc: golden/hvcc/hvfsig-f79_cl20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_cl25-hvcc: golden/hvcc/hvfsig-f79_cl25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr01-hvcc: golden/hvcc/hvfsig-f79_wr01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr02-hvcc: golden/hvcc/hvfsig-f79_wr02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr03-hvcc: golden/hvcc/hvfsig-f79_wr03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr04-hvcc: golden/hvcc/hvfsig-f79_wr04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr05-hvcc: golden/hvcc/hvfsig-f79_wr05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr06-hvcc: golden/hvcc/hvfsig-f79_wr06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr07-hvcc: golden/hvcc/hvfsig-f79_wr07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr13-hvcc: golden/hvcc/hvfsig-f79_wr13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr17-hvcc: golden/hvcc/hvfsig-f79_wr17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_wr18-hvcc: golden/hvcc/hvfsig-f79_wr18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab01-hvcc: golden/hvcc/hvfsig-f79_ab01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab02-hvcc: golden/hvcc/hvfsig-f79_ab02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab03-hvcc: golden/hvcc/hvfsig-f79_ab03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab04-hvcc: golden/hvcc/hvfsig-f79_ab04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab05-hvcc: golden/hvcc/hvfsig-f79_ab05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab06-hvcc: golden/hvcc/hvfsig-f79_ab06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab07-hvcc: golden/hvcc/hvfsig-f79_ab07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab13-hvcc: golden/hvcc/hvfsig-f79_ab13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab17-hvcc: golden/hvcc/hvfsig-f79_ab17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_ab18-hvcc: golden/hvcc/hvfsig-f79_ab18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq01-hvcc: golden/hvcc/hvfsig-f79_sq01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq02-hvcc: golden/hvcc/hvfsig-f79_sq02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq03-hvcc: golden/hvcc/hvfsig-f79_sq03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq04-hvcc: golden/hvcc/hvfsig-f79_sq04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq05-hvcc: golden/hvcc/hvfsig-f79_sq05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq06-hvcc: golden/hvcc/hvfsig-f79_sq06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq07-hvcc: golden/hvcc/hvfsig-f79_sq07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq13-hvcc: golden/hvcc/hvfsig-f79_sq13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq17-hvcc: golden/hvcc/hvfsig-f79_sq17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sq18-hvcc: golden/hvcc/hvfsig-f79_sq18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The signal unary and conversion objects `exp~`, `cos~`, `mtof~`, `ftom~`, `dbtopow~`, `dbtorms~`, `powtodb~`, `rmstodb~` (batch 11's forms, f80_*).
hvfsig-f80_ex01-hvcc: golden/hvcc/hvfsig-f80_ex01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex02-hvcc: golden/hvcc/hvfsig-f80_ex02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex03-hvcc: golden/hvcc/hvfsig-f80_ex03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex04-hvcc: golden/hvcc/hvfsig-f80_ex04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex05-hvcc: golden/hvcc/hvfsig-f80_ex05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex06-hvcc: golden/hvcc/hvfsig-f80_ex06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex07-hvcc: golden/hvcc/hvfsig-f80_ex07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex13-hvcc: golden/hvcc/hvfsig-f80_ex13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex17-hvcc: golden/hvcc/hvfsig-f80_ex17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex18-hvcc: golden/hvcc/hvfsig-f80_ex18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex19-hvcc: golden/hvcc/hvfsig-f80_ex19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ex20-hvcc: golden/hvcc/hvfsig-f80_ex20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs01-hvcc: golden/hvcc/hvfsig-f80_cs01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs02-hvcc: golden/hvcc/hvfsig-f80_cs02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs03-hvcc: golden/hvcc/hvfsig-f80_cs03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs04-hvcc: golden/hvcc/hvfsig-f80_cs04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs05-hvcc: golden/hvcc/hvfsig-f80_cs05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs06-hvcc: golden/hvcc/hvfsig-f80_cs06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs07-hvcc: golden/hvcc/hvfsig-f80_cs07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs13-hvcc: golden/hvcc/hvfsig-f80_cs13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs17-hvcc: golden/hvcc/hvfsig-f80_cs17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs20-hvcc: golden/hvcc/hvfsig-f80_cs20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt01-hvcc: golden/hvcc/hvfsig-f80_mt01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt02-hvcc: golden/hvcc/hvfsig-f80_mt02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt03-hvcc: golden/hvcc/hvfsig-f80_mt03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt04-hvcc: golden/hvcc/hvfsig-f80_mt04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt05-hvcc: golden/hvcc/hvfsig-f80_mt05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt06-hvcc: golden/hvcc/hvfsig-f80_mt06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt07-hvcc: golden/hvcc/hvfsig-f80_mt07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt17-hvcc: golden/hvcc/hvfsig-f80_mt17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt18-hvcc: golden/hvcc/hvfsig-f80_mt18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt19-hvcc: golden/hvcc/hvfsig-f80_mt19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_mt20-hvcc: golden/hvcc/hvfsig-f80_mt20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft01-hvcc: golden/hvcc/hvfsig-f80_ft01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft02-hvcc: golden/hvcc/hvfsig-f80_ft02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft03-hvcc: golden/hvcc/hvfsig-f80_ft03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft04-hvcc: golden/hvcc/hvfsig-f80_ft04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft05-hvcc: golden/hvcc/hvfsig-f80_ft05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft06-hvcc: golden/hvcc/hvfsig-f80_ft06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft07-hvcc: golden/hvcc/hvfsig-f80_ft07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft17-hvcc: golden/hvcc/hvfsig-f80_ft17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft18-hvcc: golden/hvcc/hvfsig-f80_ft18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft19-hvcc: golden/hvcc/hvfsig-f80_ft19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_ft20-hvcc: golden/hvcc/hvfsig-f80_ft20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp01-hvcc: golden/hvcc/hvfsig-f80_dp01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp02-hvcc: golden/hvcc/hvfsig-f80_dp02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp03-hvcc: golden/hvcc/hvfsig-f80_dp03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp04-hvcc: golden/hvcc/hvfsig-f80_dp04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp05-hvcc: golden/hvcc/hvfsig-f80_dp05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp06-hvcc: golden/hvcc/hvfsig-f80_dp06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp07-hvcc: golden/hvcc/hvfsig-f80_dp07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp17-hvcc: golden/hvcc/hvfsig-f80_dp17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp18-hvcc: golden/hvcc/hvfsig-f80_dp18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp19-hvcc: golden/hvcc/hvfsig-f80_dp19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp20-hvcc: golden/hvcc/hvfsig-f80_dp20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp21-hvcc: golden/hvcc/hvfsig-f80_dp21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dp22-hvcc: golden/hvcc/hvfsig-f80_dp22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr01-hvcc: golden/hvcc/hvfsig-f80_dr01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr02-hvcc: golden/hvcc/hvfsig-f80_dr02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr03-hvcc: golden/hvcc/hvfsig-f80_dr03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr04-hvcc: golden/hvcc/hvfsig-f80_dr04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr05-hvcc: golden/hvcc/hvfsig-f80_dr05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr06-hvcc: golden/hvcc/hvfsig-f80_dr06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr07-hvcc: golden/hvcc/hvfsig-f80_dr07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr17-hvcc: golden/hvcc/hvfsig-f80_dr17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr18-hvcc: golden/hvcc/hvfsig-f80_dr18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr19-hvcc: golden/hvcc/hvfsig-f80_dr19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr20-hvcc: golden/hvcc/hvfsig-f80_dr20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr21-hvcc: golden/hvcc/hvfsig-f80_dr21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_dr22-hvcc: golden/hvcc/hvfsig-f80_dr22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw01-hvcc: golden/hvcc/hvfsig-f80_pw01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw02-hvcc: golden/hvcc/hvfsig-f80_pw02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw03-hvcc: golden/hvcc/hvfsig-f80_pw03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw04-hvcc: golden/hvcc/hvfsig-f80_pw04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw05-hvcc: golden/hvcc/hvfsig-f80_pw05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw06-hvcc: golden/hvcc/hvfsig-f80_pw06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw07-hvcc: golden/hvcc/hvfsig-f80_pw07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw17-hvcc: golden/hvcc/hvfsig-f80_pw17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw18-hvcc: golden/hvcc/hvfsig-f80_pw18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw19-hvcc: golden/hvcc/hvfsig-f80_pw19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw20-hvcc: golden/hvcc/hvfsig-f80_pw20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_pw21-hvcc: golden/hvcc/hvfsig-f80_pw21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm01-hvcc: golden/hvcc/hvfsig-f80_rm01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm02-hvcc: golden/hvcc/hvfsig-f80_rm02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm03-hvcc: golden/hvcc/hvfsig-f80_rm03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm04-hvcc: golden/hvcc/hvfsig-f80_rm04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm05-hvcc: golden/hvcc/hvfsig-f80_rm05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm06-hvcc: golden/hvcc/hvfsig-f80_rm06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm07-hvcc: golden/hvcc/hvfsig-f80_rm07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm17-hvcc: golden/hvcc/hvfsig-f80_rm17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm18-hvcc: golden/hvcc/hvfsig-f80_rm18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm19-hvcc: golden/hvcc/hvfsig-f80_rm19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm20-hvcc: golden/hvcc/hvfsig-f80_rm20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_rm21-hvcc: golden/hvcc/hvfsig-f80_rm21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The signal filters `bp~`, `biquad~`, `rpole~`, `rzero~`, `rzero_rev~`, `cpole~`, `czero~`, `czero_rev~` (batch 12's forms, f81_*).
hvfsig-f81_bp01-hvcc: golden/hvcc/hvfsig-f81_bp01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp02-hvcc: golden/hvcc/hvfsig-f81_bp02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp03-hvcc: golden/hvcc/hvfsig-f81_bp03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp04-hvcc: golden/hvcc/hvfsig-f81_bp04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp05-hvcc: golden/hvcc/hvfsig-f81_bp05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp06-hvcc: golden/hvcc/hvfsig-f81_bp06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp07-hvcc: golden/hvcc/hvfsig-f81_bp07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp08-hvcc: golden/hvcc/hvfsig-f81_bp08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp09-hvcc: golden/hvcc/hvfsig-f81_bp09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp11-hvcc: golden/hvcc/hvfsig-f81_bp11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp16-hvcc: golden/hvcc/hvfsig-f81_bp16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp18-hvcc: golden/hvcc/hvfsig-f81_bp18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp19-hvcc: golden/hvcc/hvfsig-f81_bp19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp20-hvcc: golden/hvcc/hvfsig-f81_bp20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp22-hvcc: golden/hvcc/hvfsig-f81_bp22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp23-hvcc: golden/hvcc/hvfsig-f81_bp23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp24-hvcc: golden/hvcc/hvfsig-f81_bp24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp26-hvcc: golden/hvcc/hvfsig-f81_bp26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq01-hvcc: golden/hvcc/hvfsig-f81_bq01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq02-hvcc: golden/hvcc/hvfsig-f81_bq02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq03-hvcc: golden/hvcc/hvfsig-f81_bq03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq04-hvcc: golden/hvcc/hvfsig-f81_bq04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq05-hvcc: golden/hvcc/hvfsig-f81_bq05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq06-hvcc: golden/hvcc/hvfsig-f81_bq06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq07-hvcc: golden/hvcc/hvfsig-f81_bq07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq13-hvcc: golden/hvcc/hvfsig-f81_bq13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq14-hvcc: golden/hvcc/hvfsig-f81_bq14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq15-hvcc: golden/hvcc/hvfsig-f81_bq15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq16-hvcc: golden/hvcc/hvfsig-f81_bq16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq17-hvcc: golden/hvcc/hvfsig-f81_bq17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bq19-hvcc: golden/hvcc/hvfsig-f81_bq19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp01-hvcc: golden/hvcc/hvfsig-f81_rp01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp02-hvcc: golden/hvcc/hvfsig-f81_rp02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp03-hvcc: golden/hvcc/hvfsig-f81_rp03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp04-hvcc: golden/hvcc/hvfsig-f81_rp04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp05-hvcc: golden/hvcc/hvfsig-f81_rp05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp06-hvcc: golden/hvcc/hvfsig-f81_rp06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp07-hvcc: golden/hvcc/hvfsig-f81_rp07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp08-hvcc: golden/hvcc/hvfsig-f81_rp08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp09-hvcc: golden/hvcc/hvfsig-f81_rp09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp12-hvcc: golden/hvcc/hvfsig-f81_rp12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp13-hvcc: golden/hvcc/hvfsig-f81_rp13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp14-hvcc: golden/hvcc/hvfsig-f81_rp14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp15-hvcc: golden/hvcc/hvfsig-f81_rp15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp16-hvcc: golden/hvcc/hvfsig-f81_rp16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp17-hvcc: golden/hvcc/hvfsig-f81_rp17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp18-hvcc: golden/hvcc/hvfsig-f81_rp18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp19-hvcc: golden/hvcc/hvfsig-f81_rp19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz01-hvcc: golden/hvcc/hvfsig-f81_rz01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz02-hvcc: golden/hvcc/hvfsig-f81_rz02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz03-hvcc: golden/hvcc/hvfsig-f81_rz03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz04-hvcc: golden/hvcc/hvfsig-f81_rz04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz05-hvcc: golden/hvcc/hvfsig-f81_rz05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz06-hvcc: golden/hvcc/hvfsig-f81_rz06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz07-hvcc: golden/hvcc/hvfsig-f81_rz07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz10-hvcc: golden/hvcc/hvfsig-f81_rz10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz11-hvcc: golden/hvcc/hvfsig-f81_rz11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz12-hvcc: golden/hvcc/hvfsig-f81_rz12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz13-hvcc: golden/hvcc/hvfsig-f81_rz13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz14-hvcc: golden/hvcc/hvfsig-f81_rz14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz15-hvcc: golden/hvcc/hvfsig-f81_rz15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz16-hvcc: golden/hvcc/hvfsig-f81_rz16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr01-hvcc: golden/hvcc/hvfsig-f81_rr01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr02-hvcc: golden/hvcc/hvfsig-f81_rr02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr03-hvcc: golden/hvcc/hvfsig-f81_rr03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr04-hvcc: golden/hvcc/hvfsig-f81_rr04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr05-hvcc: golden/hvcc/hvfsig-f81_rr05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr06-hvcc: golden/hvcc/hvfsig-f81_rr06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr07-hvcc: golden/hvcc/hvfsig-f81_rr07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr10-hvcc: golden/hvcc/hvfsig-f81_rr10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr11-hvcc: golden/hvcc/hvfsig-f81_rr11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr12-hvcc: golden/hvcc/hvfsig-f81_rr12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr13-hvcc: golden/hvcc/hvfsig-f81_rr13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr14-hvcc: golden/hvcc/hvfsig-f81_rr14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr15-hvcc: golden/hvcc/hvfsig-f81_rr15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr16-hvcc: golden/hvcc/hvfsig-f81_rr16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp01-hvcc: golden/hvcc/hvfsig-f81_cp01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp02-hvcc: golden/hvcc/hvfsig-f81_cp02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp03-hvcc: golden/hvcc/hvfsig-f81_cp03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp04-hvcc: golden/hvcc/hvfsig-f81_cp04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp05-hvcc: golden/hvcc/hvfsig-f81_cp05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp06-hvcc: golden/hvcc/hvfsig-f81_cp06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp09-hvcc: golden/hvcc/hvfsig-f81_cp09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp10-hvcc: golden/hvcc/hvfsig-f81_cp10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp11-hvcc: golden/hvcc/hvfsig-f81_cp11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp12-hvcc: golden/hvcc/hvfsig-f81_cp12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp15-hvcc: golden/hvcc/hvfsig-f81_cp15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp16-hvcc: golden/hvcc/hvfsig-f81_cp16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp17-hvcc: golden/hvcc/hvfsig-f81_cp17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp18-hvcc: golden/hvcc/hvfsig-f81_cp18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp19-hvcc: golden/hvcc/hvfsig-f81_cp19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz02-hvcc: golden/hvcc/hvfsig-f81_cz02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz04-hvcc: golden/hvcc/hvfsig-f81_cz04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz06-hvcc: golden/hvcc/hvfsig-f81_cz06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz08-hvcc: golden/hvcc/hvfsig-f81_cz08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz16-hvcc: golden/hvcc/hvfsig-f81_cz16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr02-hvcc: golden/hvcc/hvfsig-f81_cr02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr04-hvcc: golden/hvcc/hvfsig-f81_cr04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr06-hvcc: golden/hvcc/hvfsig-f81_cr06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr16-hvcc: golden/hvcc/hvfsig-f81_cr16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The delay lines `delwrite~`, `delread~`, `vd~`, `delread4~`, the buses `s~` / `r~` and `throw~` / `catch~`, `samphold~`, `vcf~` (batch 13's forms, f82_*).
hvfsig-f82_dw01-hvcc: golden/hvcc/hvfsig-f82_dw01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw06-hvcc: golden/hvcc/hvfsig-f82_dw06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw07-hvcc: golden/hvcc/hvfsig-f82_dw07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw13-hvcc: golden/hvcc/hvfsig-f82_dw13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw14-hvcc: golden/hvcc/hvfsig-f82_dw14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw17-hvcc: golden/hvcc/hvfsig-f82_dw17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw18-hvcc: golden/hvcc/hvfsig-f82_dw18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw19-hvcc: golden/hvcc/hvfsig-f82_dw19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw20-hvcc: golden/hvcc/hvfsig-f82_dw20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd01-hvcc: golden/hvcc/hvfsig-f82_rd01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd05-hvcc: golden/hvcc/hvfsig-f82_rd05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd06-hvcc: golden/hvcc/hvfsig-f82_rd06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd07-hvcc: golden/hvcc/hvfsig-f82_rd07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd09-hvcc: golden/hvcc/hvfsig-f82_rd09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_rd19-hvcc: golden/hvcc/hvfsig-f82_rd19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd01-hvcc: golden/hvcc/hvfsig-f82_vd01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd02-hvcc: golden/hvcc/hvfsig-f82_vd02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd03-hvcc: golden/hvcc/hvfsig-f82_vd03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd04-hvcc: golden/hvcc/hvfsig-f82_vd04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd05-hvcc: golden/hvcc/hvfsig-f82_vd05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd06-hvcc: golden/hvcc/hvfsig-f82_vd06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd07-hvcc: golden/hvcc/hvfsig-f82_vd07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd10-hvcc: golden/hvcc/hvfsig-f82_vd10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd11-hvcc: golden/hvcc/hvfsig-f82_vd11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd12-hvcc: golden/hvcc/hvfsig-f82_vd12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd13-hvcc: golden/hvcc/hvfsig-f82_vd13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd16-hvcc: golden/hvcc/hvfsig-f82_vd16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd17-hvcc: golden/hvcc/hvfsig-f82_vd17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd18-hvcc: golden/hvcc/hvfsig-f82_vd18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d401-hvcc: golden/hvcc/hvfsig-f82_d401.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d402-hvcc: golden/hvcc/hvfsig-f82_d402.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d403-hvcc: golden/hvcc/hvfsig-f82_d403.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d404-hvcc: golden/hvcc/hvfsig-f82_d404.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d405-hvcc: golden/hvcc/hvfsig-f82_d405.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d406-hvcc: golden/hvcc/hvfsig-f82_d406.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d407-hvcc: golden/hvcc/hvfsig-f82_d407.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d410-hvcc: golden/hvcc/hvfsig-f82_d410.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d411-hvcc: golden/hvcc/hvfsig-f82_d411.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d412-hvcc: golden/hvcc/hvfsig-f82_d412.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d413-hvcc: golden/hvcc/hvfsig-f82_d413.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr01-hvcc: golden/hvcc/hvfsig-f82_sr01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr02-hvcc: golden/hvcc/hvfsig-f82_sr02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr03-hvcc: golden/hvcc/hvfsig-f82_sr03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr04-hvcc: golden/hvcc/hvfsig-f82_sr04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr06-hvcc: golden/hvcc/hvfsig-f82_sr06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr12-hvcc: golden/hvcc/hvfsig-f82_sr12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr13-hvcc: golden/hvcc/hvfsig-f82_sr13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr14-hvcc: golden/hvcc/hvfsig-f82_sr14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sr15-hvcc: golden/hvcc/hvfsig-f82_sr15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc01-hvcc: golden/hvcc/hvfsig-f82_tc01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc02-hvcc: golden/hvcc/hvfsig-f82_tc02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc03-hvcc: golden/hvcc/hvfsig-f82_tc03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc04-hvcc: golden/hvcc/hvfsig-f82_tc04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc06-hvcc: golden/hvcc/hvfsig-f82_tc06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc07-hvcc: golden/hvcc/hvfsig-f82_tc07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc12-hvcc: golden/hvcc/hvfsig-f82_tc12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc13-hvcc: golden/hvcc/hvfsig-f82_tc13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc14-hvcc: golden/hvcc/hvfsig-f82_tc14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc15-hvcc: golden/hvcc/hvfsig-f82_tc15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_tc18-hvcc: golden/hvcc/hvfsig-f82_tc18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh01-hvcc: golden/hvcc/hvfsig-f82_sh01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh02-hvcc: golden/hvcc/hvfsig-f82_sh02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh03-hvcc: golden/hvcc/hvfsig-f82_sh03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh11-hvcc: golden/hvcc/hvfsig-f82_sh11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh12-hvcc: golden/hvcc/hvfsig-f82_sh12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh13-hvcc: golden/hvcc/hvfsig-f82_sh13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh14-hvcc: golden/hvcc/hvfsig-f82_sh14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh15-hvcc: golden/hvcc/hvfsig-f82_sh15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc01-hvcc: golden/hvcc/hvfsig-f82_vc01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc02-hvcc: golden/hvcc/hvfsig-f82_vc02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc03-hvcc: golden/hvcc/hvfsig-f82_vc03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc04-hvcc: golden/hvcc/hvfsig-f82_vc04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc05-hvcc: golden/hvcc/hvfsig-f82_vc05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc06-hvcc: golden/hvcc/hvfsig-f82_vc06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc07-hvcc: golden/hvcc/hvfsig-f82_vc07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc08-hvcc: golden/hvcc/hvfsig-f82_vc08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc09-hvcc: golden/hvcc/hvfsig-f82_vc09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc10-hvcc: golden/hvcc/hvfsig-f82_vc10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc11-hvcc: golden/hvcc/hvfsig-f82_vc11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc12-hvcc: golden/hvcc/hvfsig-f82_vc12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc13-hvcc: golden/hvcc/hvfsig-f82_vc13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc14-hvcc: golden/hvcc/hvfsig-f82_vc14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc15-hvcc: golden/hvcc/hvfsig-f82_vc15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc16-hvcc: golden/hvcc/hvfsig-f82_vc16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc17-hvcc: golden/hvcc/hvfsig-f82_vc17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc18-hvcc: golden/hvcc/hvfsig-f82_vc18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc23-hvcc: golden/hvcc/hvfsig-f82_vc23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc24-hvcc: golden/hvcc/hvfsig-f82_vc24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `bp~` / `hip~` / `sig~` / `osc~` / `phasor~` list probes, and plain-`inlet~` rows of the batch-12 filters (b82_*, f81_*; their probes harness/testdata/bp-cycle82/probes/).
hvfsig-f81_bp14-hvcc: golden/hvcc/hvfsig-f81_bp14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_bp17-hvcc: golden/hvcc/hvfsig-f81_bp17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp10-hvcc: golden/hvcc/hvfsig-f81_rp10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rp11-hvcc: golden/hvcc/hvfsig-f81_rp11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz08-hvcc: golden/hvcc/hvfsig-f81_rz08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rz09-hvcc: golden/hvcc/hvfsig-f81_rz09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr08-hvcc: golden/hvcc/hvfsig-f81_rr08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_rr09-hvcc: golden/hvcc/hvfsig-f81_rr09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cp13-hvcc: golden/hvcc/hvfsig-f81_cp13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l02-hvcc: golden/hvcc/hvfsig-b82_l02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l03-hvcc: golden/hvcc/hvfsig-b82_l03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l04-hvcc: golden/hvcc/hvfsig-b82_l04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l05-hvcc: golden/hvcc/hvfsig-b82_l05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l06-hvcc: golden/hvcc/hvfsig-b82_l06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l07-hvcc: golden/hvcc/hvfsig-b82_l07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l08-hvcc: golden/hvcc/hvfsig-b82_l08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l09-hvcc: golden/hvcc/hvfsig-b82_l09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_l11-hvcc: golden/hvcc/hvfsig-b82_l11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a05-hvcc: golden/hvcc/hvfsig-b82_a05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a06-hvcc: golden/hvcc/hvfsig-b82_a06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a07-hvcc: golden/hvcc/hvfsig-b82_a07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `dac~` (batch 14's signal forms, f83_da*).
hvfsig-f83_da01-hvcc: golden/hvcc/hvfsig-f83_da01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da02-hvcc: golden/hvcc/hvfsig-f83_da02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da03-hvcc: golden/hvcc/hvfsig-f83_da03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da04-hvcc: golden/hvcc/hvfsig-f83_da04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da15-hvcc: golden/hvcc/hvfsig-f83_da15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da17-hvcc: golden/hvcc/hvfsig-f83_da17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da18-hvcc: golden/hvcc/hvfsig-f83_da18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `lop~` / `hip~` / `vcf~` list probes, and batch 10's `-~`, `/~`, `max~`, `min~` with a list or a second signal into the right inlet (b82_*, b83_*: harness/testdata/bp-cycle82/, lists-cycle83/; f79_*).
hvfsig-f79_sb10-hvcc: golden/hvcc/hvfsig-f79_sb10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb13-hvcc: golden/hvcc/hvfsig-f79_sb13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb17-hvcc: golden/hvcc/hvfsig-f79_sb17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb18-hvcc: golden/hvcc/hvfsig-f79_sb18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb20-hvcc: golden/hvcc/hvfsig-f79_sb20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_sb21-hvcc: golden/hvcc/hvfsig-f79_sb21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv03-hvcc: golden/hvcc/hvfsig-f79_dv03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv10-hvcc: golden/hvcc/hvfsig-f79_dv10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv13-hvcc: golden/hvcc/hvfsig-f79_dv13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv17-hvcc: golden/hvcc/hvfsig-f79_dv17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv18-hvcc: golden/hvcc/hvfsig-f79_dv18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv20-hvcc: golden/hvcc/hvfsig-f79_dv20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_dv21-hvcc: golden/hvcc/hvfsig-f79_dv21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx03-hvcc: golden/hvcc/hvfsig-f79_mx03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx10-hvcc: golden/hvcc/hvfsig-f79_mx10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx13-hvcc: golden/hvcc/hvfsig-f79_mx13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx17-hvcc: golden/hvcc/hvfsig-f79_mx17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx18-hvcc: golden/hvcc/hvfsig-f79_mx18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx20-hvcc: golden/hvcc/hvfsig-f79_mx20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mx21-hvcc: golden/hvcc/hvfsig-f79_mx21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn03-hvcc: golden/hvcc/hvfsig-f79_mn03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn10-hvcc: golden/hvcc/hvfsig-f79_mn10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn13-hvcc: golden/hvcc/hvfsig-f79_mn13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn17-hvcc: golden/hvcc/hvfsig-f79_mn17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn18-hvcc: golden/hvcc/hvfsig-f79_mn18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn20-hvcc: golden/hvcc/hvfsig-f79_mn20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f79_mn21-hvcc: golden/hvcc/hvfsig-f79_mn21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c01-hvcc: golden/hvcc/hvfsig-b83_c01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c02-hvcc: golden/hvcc/hvfsig-b83_c02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c03-hvcc: golden/hvcc/hvfsig-b83_c03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c04-hvcc: golden/hvcc/hvfsig-b83_c04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c05-hvcc: golden/hvcc/hvfsig-b83_c05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c06-hvcc: golden/hvcc/hvfsig-b83_c06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c07-hvcc: golden/hvcc/hvfsig-b83_c07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_c08-hvcc: golden/hvcc/hvfsig-b83_c08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v01-hvcc: golden/hvcc/hvfsig-b83_v01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v02-hvcc: golden/hvcc/hvfsig-b83_v02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v03-hvcc: golden/hvcc/hvfsig-b83_v03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v04-hvcc: golden/hvcc/hvfsig-b83_v04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v05-hvcc: golden/hvcc/hvfsig-b83_v05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v06-hvcc: golden/hvcc/hvfsig-b83_v06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_v07-hvcc: golden/hvcc/hvfsig-b83_v07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b83_h01-hvcc: golden/hvcc/hvfsig-b83_h01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a01-hvcc: golden/hvcc/hvfsig-b82_a01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a02-hvcc: golden/hvcc/hvfsig-b82_a02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a03-hvcc: golden/hvcc/hvfsig-b82_a03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a09-hvcc: golden/hvcc/hvfsig-b82_a09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a10-hvcc: golden/hvcc/hvfsig-b82_a10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-b82_a11-hvcc: golden/hvcc/hvfsig-b82_a11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# Several `dac~` summed into the shared output buffers in hvcc's order: batch 14's probes, its characterisation probes (c83_*) and the several-`dac~` probes (d84_*, harness/testdata/dac-cycle84/probes/; d84_abs loads the abstraction d84dacab.pd).
hvfsig-f83_da12-hvcc: golden/hvcc/hvfsig-f83_da12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f83_da13-hvcc: golden/hvcc/hvfsig-f83_da13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-c83_two_dac_lr-hvcc: golden/hvcc/hvfsig-c83_two_dac_lr.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-c83_two_dac_second_only-hvcc: golden/hvcc/hvfsig-c83_two_dac_second_only.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_two_one_ch-hvcc: golden/hvcc/hvfsig-d84_two_one_ch.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_sub_root-hvcc: golden/hvcc/hvfsig-d84_sub_root.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_mixed_args-hvcc: golden/hvcc/hvfsig-d84_mixed_args.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_three_assoc-hvcc: golden/hvcc/hvfsig-d84_three_assoc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_three_sub-hvcc: golden/hvcc/hvfsig-d84_three_sub.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_three_subout-hvcc: golden/hvcc/hvfsig-d84_three_subout.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_abs-hvcc: golden/hvcc/hvfsig-d84_abs.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d84_unconn_mid-hvcc: golden/hvcc/hvfsig-d84_unconn_mid.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# A message into a plain `inlet~` of `samphold~`, `vd~`, `delread4~`, `vcf~` (dropped: a control-only inlet reads hvcc's ZERO buffer), an unconnected signal inlet of `samphold~` / `vd~` / `delread4~` / `vcf~`'s inlet 0 (reads ZERO), `samphold~`'s unused creation arguments (f82_*, p86_*: harness/testdata/delay-cycle86/probes/; e*, h*, r70_*: harness/testdata/{fm6-cycle70,judge-probes-cycle33,sigbr-cycle38}/herr/).
hvfsig-f82_sh04-hvcc: golden/hvcc/hvfsig-f82_sh04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh05-hvcc: golden/hvcc/hvfsig-f82_sh05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh06-hvcc: golden/hvcc/hvfsig-f82_sh06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh07-hvcc: golden/hvcc/hvfsig-f82_sh07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh08-hvcc: golden/hvcc/hvfsig-f82_sh08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh09-hvcc: golden/hvcc/hvfsig-f82_sh09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_sh10-hvcc: golden/hvcc/hvfsig-f82_sh10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd08-hvcc: golden/hvcc/hvfsig-f82_vd08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vd09-hvcc: golden/hvcc/hvfsig-f82_vd09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d408-hvcc: golden/hvcc/hvfsig-f82_d408.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_d409-hvcc: golden/hvcc/hvfsig-f82_d409.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc19-hvcc: golden/hvcc/hvfsig-f82_vc19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_vc20-hvcc: golden/hvcc/hvfsig-f82_vc20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh01-hvcc: golden/hvcc/hvfsig-p86_sh01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh02-hvcc: golden/hvcc/hvfsig-p86_sh02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh03-hvcc: golden/hvcc/hvfsig-p86_sh03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh04-hvcc: golden/hvcc/hvfsig-p86_sh04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh05-hvcc: golden/hvcc/hvfsig-p86_sh05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_sh06-hvcc: golden/hvcc/hvfsig-p86_sh06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vd01-hvcc: golden/hvcc/hvfsig-p86_vd01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vd02-hvcc: golden/hvcc/hvfsig-p86_vd02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vd03-hvcc: golden/hvcc/hvfsig-p86_vd03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_d401-hvcc: golden/hvcc/hvfsig-p86_d401.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_d402-hvcc: golden/hvcc/hvfsig-p86_d402.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_d403-hvcc: golden/hvcc/hvfsig-p86_d403.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc01-hvcc: golden/hvcc/hvfsig-p86_vc01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc02-hvcc: golden/hvcc/hvfsig-p86_vc02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc03-hvcc: golden/hvcc/hvfsig-p86_vc03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc04-hvcc: golden/hvcc/hvfsig-p86_vc04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc05-hvcc: golden/hvcc/hvfsig-p86_vc05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc06-hvcc: golden/hvcc/hvfsig-p86_vc06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-p86_vc07-hvcc: golden/hvcc/hvfsig-p86_vc07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-h1_noinlet-hvcc: golden/hvcc/hvfsig-h1_noinlet.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-h3_msg-hvcc: golden/hvcc/hvfsig-h3_msg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-e06_samphold_noctl-hvcc: golden/hvcc/hvfsig-e06_samphold_noctl.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-e07_samphold_arg-hvcc: golden/hvcc/hvfsig-e07_samphold_arg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-e10_msg_samphold-hvcc: golden/hvcc/hvfsig-e10_msg_samphold.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-r70_01_vcf_q_queue_not_taken-hvcc: golden/hvcc/hvfsig-r70_01_vcf_q_queue_not_taken.out
	exact $@ $^
	trace $@ $^
	fma $@ $^
