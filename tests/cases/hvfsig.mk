# pdlang's hvcc-mode signal probes of the form inventory (harness/forms/probes/): the sig leg of the forms gate
# (harness/forms/gate.py, harness/sweep.py), list by list as it moves here. Each patch is a verbatim copy of a probe
# in harness/forms/probes/, which harness/irdiff_mode.sh still reads, judged against mainline hvcc's own C (the hvcc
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
