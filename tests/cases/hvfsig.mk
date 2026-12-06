# pdlang's hvcc-mode signal probes of the form inventory (the forms batches' probes, `3539ec72:harness/forms/probes/`,
# and the probes of its follow-up lists in harness/testdata/<topic>/): every passing signal row of the inventory, under
# one comment per row list. Each patch is a verbatim copy of such a probe (an abstraction it loads beside it under
# its own name), judged against mainline hvcc's own C (the hvcc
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

# `bp~` / `hip~` / `sig~` / `osc~` / `phasor~` list probes, and plain-`inlet~` rows of the batch-12 filters (b82_*, f81_*; their probes 5d0d5ee1:harness/testdata/bp-cycle82/probes/).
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

# `lop~` / `hip~` / `vcf~` list probes, and batch 10's `-~`, `/~`, `max~`, `min~` with a list or a second signal into the right inlet (b82_*, b83_*: 5d0d5ee1:harness/testdata/bp-cycle82/, lists-cycle83/; f79_*).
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

# Several `dac~` summed into the shared output buffers in hvcc's order: batch 14's probes, its characterisation probes (c83_*) and the several-`dac~` probes (d84_*, crates/pdlang-codegen/testdata/dac-cycle84/probes/; d84_abs loads the abstraction d84dacab.pd).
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

# A message into a plain `inlet~` of `samphold~`, `vd~`, `delread4~`, `vcf~` (dropped: a control-only inlet reads hvcc's ZERO buffer), an unconnected signal inlet of `samphold~` / `vd~` / `delread4~` / `vcf~`'s inlet 0 (reads ZERO), `samphold~`'s unused creation arguments (f82_*, p86_*: crates/pdlang-codegen/testdata/delay-cycle86/probes/; e*, h*, r70_*: harness/testdata/{fm6-cycle70,judge-probes-cycle33,sigbr-cycle38}/herr/).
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

# The cyclone comparison and bitwise signal objects `lessthan~`, `greaterthan~`, `lessthaneq~`, `greaterthaneq~`, `equals~`, `notequals~`, `bitand~`, `bitor~`, `bitxor~`, `bitnot~` (batch 19's forms, f88_*; f88_<op>39, f88_<op>27 and f88_bn20 load the abstraction f88x_<op>.pd).
hvfsig-f88_lt01-hvcc: golden/hvcc/hvfsig-f88_lt01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt02-hvcc: golden/hvcc/hvfsig-f88_lt02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt05-hvcc: golden/hvcc/hvfsig-f88_lt05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt07-hvcc: golden/hvcc/hvfsig-f88_lt07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt08-hvcc: golden/hvcc/hvfsig-f88_lt08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt09-hvcc: golden/hvcc/hvfsig-f88_lt09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt14-hvcc: golden/hvcc/hvfsig-f88_lt14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt19-hvcc: golden/hvcc/hvfsig-f88_lt19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt22-hvcc: golden/hvcc/hvfsig-f88_lt22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt23-hvcc: golden/hvcc/hvfsig-f88_lt23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt24-hvcc: golden/hvcc/hvfsig-f88_lt24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt25-hvcc: golden/hvcc/hvfsig-f88_lt25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt26-hvcc: golden/hvcc/hvfsig-f88_lt26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt27-hvcc: golden/hvcc/hvfsig-f88_lt27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt28-hvcc: golden/hvcc/hvfsig-f88_lt28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt31-hvcc: golden/hvcc/hvfsig-f88_lt31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt32-hvcc: golden/hvcc/hvfsig-f88_lt32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt33-hvcc: golden/hvcc/hvfsig-f88_lt33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt34-hvcc: golden/hvcc/hvfsig-f88_lt34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt35-hvcc: golden/hvcc/hvfsig-f88_lt35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt36-hvcc: golden/hvcc/hvfsig-f88_lt36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt37-hvcc: golden/hvcc/hvfsig-f88_lt37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt38-hvcc: golden/hvcc/hvfsig-f88_lt38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt39-hvcc: golden/hvcc/hvfsig-f88_lt39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt40-hvcc: golden/hvcc/hvfsig-f88_lt40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt41-hvcc: golden/hvcc/hvfsig-f88_lt41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt01-hvcc: golden/hvcc/hvfsig-f88_gt01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt02-hvcc: golden/hvcc/hvfsig-f88_gt02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt05-hvcc: golden/hvcc/hvfsig-f88_gt05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt07-hvcc: golden/hvcc/hvfsig-f88_gt07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt08-hvcc: golden/hvcc/hvfsig-f88_gt08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt09-hvcc: golden/hvcc/hvfsig-f88_gt09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt14-hvcc: golden/hvcc/hvfsig-f88_gt14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt19-hvcc: golden/hvcc/hvfsig-f88_gt19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt22-hvcc: golden/hvcc/hvfsig-f88_gt22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt23-hvcc: golden/hvcc/hvfsig-f88_gt23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt24-hvcc: golden/hvcc/hvfsig-f88_gt24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt25-hvcc: golden/hvcc/hvfsig-f88_gt25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt26-hvcc: golden/hvcc/hvfsig-f88_gt26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt27-hvcc: golden/hvcc/hvfsig-f88_gt27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt28-hvcc: golden/hvcc/hvfsig-f88_gt28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt31-hvcc: golden/hvcc/hvfsig-f88_gt31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt32-hvcc: golden/hvcc/hvfsig-f88_gt32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt33-hvcc: golden/hvcc/hvfsig-f88_gt33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt34-hvcc: golden/hvcc/hvfsig-f88_gt34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt35-hvcc: golden/hvcc/hvfsig-f88_gt35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt36-hvcc: golden/hvcc/hvfsig-f88_gt36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt37-hvcc: golden/hvcc/hvfsig-f88_gt37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt38-hvcc: golden/hvcc/hvfsig-f88_gt38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt39-hvcc: golden/hvcc/hvfsig-f88_gt39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt40-hvcc: golden/hvcc/hvfsig-f88_gt40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt41-hvcc: golden/hvcc/hvfsig-f88_gt41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le01-hvcc: golden/hvcc/hvfsig-f88_le01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le02-hvcc: golden/hvcc/hvfsig-f88_le02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le05-hvcc: golden/hvcc/hvfsig-f88_le05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le07-hvcc: golden/hvcc/hvfsig-f88_le07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le08-hvcc: golden/hvcc/hvfsig-f88_le08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le09-hvcc: golden/hvcc/hvfsig-f88_le09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le14-hvcc: golden/hvcc/hvfsig-f88_le14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le19-hvcc: golden/hvcc/hvfsig-f88_le19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le22-hvcc: golden/hvcc/hvfsig-f88_le22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le23-hvcc: golden/hvcc/hvfsig-f88_le23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le24-hvcc: golden/hvcc/hvfsig-f88_le24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le25-hvcc: golden/hvcc/hvfsig-f88_le25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le26-hvcc: golden/hvcc/hvfsig-f88_le26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le27-hvcc: golden/hvcc/hvfsig-f88_le27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le28-hvcc: golden/hvcc/hvfsig-f88_le28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le31-hvcc: golden/hvcc/hvfsig-f88_le31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le32-hvcc: golden/hvcc/hvfsig-f88_le32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le33-hvcc: golden/hvcc/hvfsig-f88_le33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le34-hvcc: golden/hvcc/hvfsig-f88_le34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le35-hvcc: golden/hvcc/hvfsig-f88_le35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le36-hvcc: golden/hvcc/hvfsig-f88_le36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le37-hvcc: golden/hvcc/hvfsig-f88_le37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le38-hvcc: golden/hvcc/hvfsig-f88_le38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le39-hvcc: golden/hvcc/hvfsig-f88_le39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le40-hvcc: golden/hvcc/hvfsig-f88_le40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le41-hvcc: golden/hvcc/hvfsig-f88_le41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge01-hvcc: golden/hvcc/hvfsig-f88_ge01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge02-hvcc: golden/hvcc/hvfsig-f88_ge02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge05-hvcc: golden/hvcc/hvfsig-f88_ge05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge07-hvcc: golden/hvcc/hvfsig-f88_ge07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge08-hvcc: golden/hvcc/hvfsig-f88_ge08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge09-hvcc: golden/hvcc/hvfsig-f88_ge09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge14-hvcc: golden/hvcc/hvfsig-f88_ge14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge19-hvcc: golden/hvcc/hvfsig-f88_ge19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge22-hvcc: golden/hvcc/hvfsig-f88_ge22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge23-hvcc: golden/hvcc/hvfsig-f88_ge23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge24-hvcc: golden/hvcc/hvfsig-f88_ge24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge25-hvcc: golden/hvcc/hvfsig-f88_ge25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge26-hvcc: golden/hvcc/hvfsig-f88_ge26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge27-hvcc: golden/hvcc/hvfsig-f88_ge27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge28-hvcc: golden/hvcc/hvfsig-f88_ge28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge31-hvcc: golden/hvcc/hvfsig-f88_ge31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge32-hvcc: golden/hvcc/hvfsig-f88_ge32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge33-hvcc: golden/hvcc/hvfsig-f88_ge33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge34-hvcc: golden/hvcc/hvfsig-f88_ge34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge35-hvcc: golden/hvcc/hvfsig-f88_ge35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge36-hvcc: golden/hvcc/hvfsig-f88_ge36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge37-hvcc: golden/hvcc/hvfsig-f88_ge37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge38-hvcc: golden/hvcc/hvfsig-f88_ge38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge39-hvcc: golden/hvcc/hvfsig-f88_ge39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge40-hvcc: golden/hvcc/hvfsig-f88_ge40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge41-hvcc: golden/hvcc/hvfsig-f88_ge41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq01-hvcc: golden/hvcc/hvfsig-f88_eq01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq02-hvcc: golden/hvcc/hvfsig-f88_eq02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq05-hvcc: golden/hvcc/hvfsig-f88_eq05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq07-hvcc: golden/hvcc/hvfsig-f88_eq07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq08-hvcc: golden/hvcc/hvfsig-f88_eq08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq09-hvcc: golden/hvcc/hvfsig-f88_eq09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq14-hvcc: golden/hvcc/hvfsig-f88_eq14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq19-hvcc: golden/hvcc/hvfsig-f88_eq19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq22-hvcc: golden/hvcc/hvfsig-f88_eq22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq23-hvcc: golden/hvcc/hvfsig-f88_eq23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq24-hvcc: golden/hvcc/hvfsig-f88_eq24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq25-hvcc: golden/hvcc/hvfsig-f88_eq25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq26-hvcc: golden/hvcc/hvfsig-f88_eq26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq27-hvcc: golden/hvcc/hvfsig-f88_eq27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq28-hvcc: golden/hvcc/hvfsig-f88_eq28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq31-hvcc: golden/hvcc/hvfsig-f88_eq31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq32-hvcc: golden/hvcc/hvfsig-f88_eq32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq33-hvcc: golden/hvcc/hvfsig-f88_eq33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq34-hvcc: golden/hvcc/hvfsig-f88_eq34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq35-hvcc: golden/hvcc/hvfsig-f88_eq35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq36-hvcc: golden/hvcc/hvfsig-f88_eq36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq37-hvcc: golden/hvcc/hvfsig-f88_eq37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq38-hvcc: golden/hvcc/hvfsig-f88_eq38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq39-hvcc: golden/hvcc/hvfsig-f88_eq39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq40-hvcc: golden/hvcc/hvfsig-f88_eq40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq41-hvcc: golden/hvcc/hvfsig-f88_eq41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne01-hvcc: golden/hvcc/hvfsig-f88_ne01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne02-hvcc: golden/hvcc/hvfsig-f88_ne02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne05-hvcc: golden/hvcc/hvfsig-f88_ne05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne07-hvcc: golden/hvcc/hvfsig-f88_ne07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne08-hvcc: golden/hvcc/hvfsig-f88_ne08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne09-hvcc: golden/hvcc/hvfsig-f88_ne09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne14-hvcc: golden/hvcc/hvfsig-f88_ne14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne19-hvcc: golden/hvcc/hvfsig-f88_ne19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne22-hvcc: golden/hvcc/hvfsig-f88_ne22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne23-hvcc: golden/hvcc/hvfsig-f88_ne23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne24-hvcc: golden/hvcc/hvfsig-f88_ne24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne25-hvcc: golden/hvcc/hvfsig-f88_ne25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne26-hvcc: golden/hvcc/hvfsig-f88_ne26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne27-hvcc: golden/hvcc/hvfsig-f88_ne27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne28-hvcc: golden/hvcc/hvfsig-f88_ne28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne31-hvcc: golden/hvcc/hvfsig-f88_ne31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne32-hvcc: golden/hvcc/hvfsig-f88_ne32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne33-hvcc: golden/hvcc/hvfsig-f88_ne33.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne34-hvcc: golden/hvcc/hvfsig-f88_ne34.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne35-hvcc: golden/hvcc/hvfsig-f88_ne35.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne36-hvcc: golden/hvcc/hvfsig-f88_ne36.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne37-hvcc: golden/hvcc/hvfsig-f88_ne37.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne38-hvcc: golden/hvcc/hvfsig-f88_ne38.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne39-hvcc: golden/hvcc/hvfsig-f88_ne39.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne40-hvcc: golden/hvcc/hvfsig-f88_ne40.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne41-hvcc: golden/hvcc/hvfsig-f88_ne41.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba01-hvcc: golden/hvcc/hvfsig-f88_ba01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba02-hvcc: golden/hvcc/hvfsig-f88_ba02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba09-hvcc: golden/hvcc/hvfsig-f88_ba09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba10-hvcc: golden/hvcc/hvfsig-f88_ba10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba11-hvcc: golden/hvcc/hvfsig-f88_ba11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba12-hvcc: golden/hvcc/hvfsig-f88_ba12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba13-hvcc: golden/hvcc/hvfsig-f88_ba13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba14-hvcc: golden/hvcc/hvfsig-f88_ba14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba17-hvcc: golden/hvcc/hvfsig-f88_ba17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba18-hvcc: golden/hvcc/hvfsig-f88_ba18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba19-hvcc: golden/hvcc/hvfsig-f88_ba19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba20-hvcc: golden/hvcc/hvfsig-f88_ba20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba21-hvcc: golden/hvcc/hvfsig-f88_ba21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba23-hvcc: golden/hvcc/hvfsig-f88_ba23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba24-hvcc: golden/hvcc/hvfsig-f88_ba24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba25-hvcc: golden/hvcc/hvfsig-f88_ba25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba26-hvcc: golden/hvcc/hvfsig-f88_ba26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba27-hvcc: golden/hvcc/hvfsig-f88_ba27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba28-hvcc: golden/hvcc/hvfsig-f88_ba28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba31-hvcc: golden/hvcc/hvfsig-f88_ba31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba32-hvcc: golden/hvcc/hvfsig-f88_ba32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo01-hvcc: golden/hvcc/hvfsig-f88_bo01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo02-hvcc: golden/hvcc/hvfsig-f88_bo02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo09-hvcc: golden/hvcc/hvfsig-f88_bo09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo10-hvcc: golden/hvcc/hvfsig-f88_bo10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo11-hvcc: golden/hvcc/hvfsig-f88_bo11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo12-hvcc: golden/hvcc/hvfsig-f88_bo12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo13-hvcc: golden/hvcc/hvfsig-f88_bo13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo14-hvcc: golden/hvcc/hvfsig-f88_bo14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo18-hvcc: golden/hvcc/hvfsig-f88_bo18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo19-hvcc: golden/hvcc/hvfsig-f88_bo19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo20-hvcc: golden/hvcc/hvfsig-f88_bo20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo21-hvcc: golden/hvcc/hvfsig-f88_bo21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo23-hvcc: golden/hvcc/hvfsig-f88_bo23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo24-hvcc: golden/hvcc/hvfsig-f88_bo24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo25-hvcc: golden/hvcc/hvfsig-f88_bo25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo26-hvcc: golden/hvcc/hvfsig-f88_bo26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo27-hvcc: golden/hvcc/hvfsig-f88_bo27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo28-hvcc: golden/hvcc/hvfsig-f88_bo28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo31-hvcc: golden/hvcc/hvfsig-f88_bo31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo32-hvcc: golden/hvcc/hvfsig-f88_bo32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx01-hvcc: golden/hvcc/hvfsig-f88_bx01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx02-hvcc: golden/hvcc/hvfsig-f88_bx02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx09-hvcc: golden/hvcc/hvfsig-f88_bx09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx10-hvcc: golden/hvcc/hvfsig-f88_bx10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx11-hvcc: golden/hvcc/hvfsig-f88_bx11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx12-hvcc: golden/hvcc/hvfsig-f88_bx12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx13-hvcc: golden/hvcc/hvfsig-f88_bx13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx14-hvcc: golden/hvcc/hvfsig-f88_bx14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx18-hvcc: golden/hvcc/hvfsig-f88_bx18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx19-hvcc: golden/hvcc/hvfsig-f88_bx19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx20-hvcc: golden/hvcc/hvfsig-f88_bx20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx21-hvcc: golden/hvcc/hvfsig-f88_bx21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx23-hvcc: golden/hvcc/hvfsig-f88_bx23.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx24-hvcc: golden/hvcc/hvfsig-f88_bx24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx25-hvcc: golden/hvcc/hvfsig-f88_bx25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx26-hvcc: golden/hvcc/hvfsig-f88_bx26.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx27-hvcc: golden/hvcc/hvfsig-f88_bx27.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx28-hvcc: golden/hvcc/hvfsig-f88_bx28.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx31-hvcc: golden/hvcc/hvfsig-f88_bx31.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx32-hvcc: golden/hvcc/hvfsig-f88_bx32.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn01-hvcc: golden/hvcc/hvfsig-f88_bn01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn02-hvcc: golden/hvcc/hvfsig-f88_bn02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn03-hvcc: golden/hvcc/hvfsig-f88_bn03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn04-hvcc: golden/hvcc/hvfsig-f88_bn04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn05-hvcc: golden/hvcc/hvfsig-f88_bn05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn06-hvcc: golden/hvcc/hvfsig-f88_bn06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn10-hvcc: golden/hvcc/hvfsig-f88_bn10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn11-hvcc: golden/hvcc/hvfsig-f88_bn11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn15-hvcc: golden/hvcc/hvfsig-f88_bn15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn16-hvcc: golden/hvcc/hvfsig-f88_bn16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn18-hvcc: golden/hvcc/hvfsig-f88_bn18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn19-hvcc: golden/hvcc/hvfsig-f88_bn19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn20-hvcc: golden/hvcc/hvfsig-f88_bn20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn21-hvcc: golden/hvcc/hvfsig-f88_bn21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn22-hvcc: golden/hvcc/hvfsig-f88_bn22.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn24-hvcc: golden/hvcc/hvfsig-f88_bn24.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The batch-19 forms of the six cyclone comparisons pdlang once refused (ids 03 04 10 13 15 16 17 18 20 21 of each), then the own probes f90_cy01..cy15 (5d0d5ee1:harness/testdata/cyccmp-cycle90/probes/).
hvfsig-f88_lt03-hvcc: golden/hvcc/hvfsig-f88_lt03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt04-hvcc: golden/hvcc/hvfsig-f88_lt04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt10-hvcc: golden/hvcc/hvfsig-f88_lt10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt13-hvcc: golden/hvcc/hvfsig-f88_lt13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt15-hvcc: golden/hvcc/hvfsig-f88_lt15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt16-hvcc: golden/hvcc/hvfsig-f88_lt16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt17-hvcc: golden/hvcc/hvfsig-f88_lt17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt18-hvcc: golden/hvcc/hvfsig-f88_lt18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt20-hvcc: golden/hvcc/hvfsig-f88_lt20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_lt21-hvcc: golden/hvcc/hvfsig-f88_lt21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt03-hvcc: golden/hvcc/hvfsig-f88_gt03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt04-hvcc: golden/hvcc/hvfsig-f88_gt04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt10-hvcc: golden/hvcc/hvfsig-f88_gt10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt13-hvcc: golden/hvcc/hvfsig-f88_gt13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt15-hvcc: golden/hvcc/hvfsig-f88_gt15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt16-hvcc: golden/hvcc/hvfsig-f88_gt16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt17-hvcc: golden/hvcc/hvfsig-f88_gt17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt18-hvcc: golden/hvcc/hvfsig-f88_gt18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt20-hvcc: golden/hvcc/hvfsig-f88_gt20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_gt21-hvcc: golden/hvcc/hvfsig-f88_gt21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le03-hvcc: golden/hvcc/hvfsig-f88_le03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le04-hvcc: golden/hvcc/hvfsig-f88_le04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le10-hvcc: golden/hvcc/hvfsig-f88_le10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le13-hvcc: golden/hvcc/hvfsig-f88_le13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le15-hvcc: golden/hvcc/hvfsig-f88_le15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le16-hvcc: golden/hvcc/hvfsig-f88_le16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le17-hvcc: golden/hvcc/hvfsig-f88_le17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le18-hvcc: golden/hvcc/hvfsig-f88_le18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le20-hvcc: golden/hvcc/hvfsig-f88_le20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_le21-hvcc: golden/hvcc/hvfsig-f88_le21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge03-hvcc: golden/hvcc/hvfsig-f88_ge03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge04-hvcc: golden/hvcc/hvfsig-f88_ge04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge10-hvcc: golden/hvcc/hvfsig-f88_ge10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge13-hvcc: golden/hvcc/hvfsig-f88_ge13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge15-hvcc: golden/hvcc/hvfsig-f88_ge15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge16-hvcc: golden/hvcc/hvfsig-f88_ge16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge17-hvcc: golden/hvcc/hvfsig-f88_ge17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge18-hvcc: golden/hvcc/hvfsig-f88_ge18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge20-hvcc: golden/hvcc/hvfsig-f88_ge20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ge21-hvcc: golden/hvcc/hvfsig-f88_ge21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq03-hvcc: golden/hvcc/hvfsig-f88_eq03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq04-hvcc: golden/hvcc/hvfsig-f88_eq04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq10-hvcc: golden/hvcc/hvfsig-f88_eq10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq13-hvcc: golden/hvcc/hvfsig-f88_eq13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq15-hvcc: golden/hvcc/hvfsig-f88_eq15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq16-hvcc: golden/hvcc/hvfsig-f88_eq16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq17-hvcc: golden/hvcc/hvfsig-f88_eq17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq18-hvcc: golden/hvcc/hvfsig-f88_eq18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq20-hvcc: golden/hvcc/hvfsig-f88_eq20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_eq21-hvcc: golden/hvcc/hvfsig-f88_eq21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne03-hvcc: golden/hvcc/hvfsig-f88_ne03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne04-hvcc: golden/hvcc/hvfsig-f88_ne04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne10-hvcc: golden/hvcc/hvfsig-f88_ne10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne13-hvcc: golden/hvcc/hvfsig-f88_ne13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne15-hvcc: golden/hvcc/hvfsig-f88_ne15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne16-hvcc: golden/hvcc/hvfsig-f88_ne16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne17-hvcc: golden/hvcc/hvfsig-f88_ne17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne18-hvcc: golden/hvcc/hvfsig-f88_ne18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne20-hvcc: golden/hvcc/hvfsig-f88_ne20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ne21-hvcc: golden/hvcc/hvfsig-f88_ne21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy01-hvcc: golden/hvcc/hvfsig-f90_cy01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy02-hvcc: golden/hvcc/hvfsig-f90_cy02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy03-hvcc: golden/hvcc/hvfsig-f90_cy03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy04-hvcc: golden/hvcc/hvfsig-f90_cy04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy05-hvcc: golden/hvcc/hvfsig-f90_cy05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy06-hvcc: golden/hvcc/hvfsig-f90_cy06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy07-hvcc: golden/hvcc/hvfsig-f90_cy07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy08-hvcc: golden/hvcc/hvfsig-f90_cy08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy09-hvcc: golden/hvcc/hvfsig-f90_cy09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy10-hvcc: golden/hvcc/hvfsig-f90_cy10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy11-hvcc: golden/hvcc/hvfsig-f90_cy11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy12-hvcc: golden/hvcc/hvfsig-f90_cy12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy13-hvcc: golden/hvcc/hvfsig-f90_cy13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy14-hvcc: golden/hvcc/hvfsig-f90_cy14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f90_cy15-hvcc: golden/hvcc/hvfsig-f90_cy15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The batch-19 forms of the four cyclone bitwise objects with a creation argument hvcc's libs/cyclone abstraction ignores (ba03 ba04 ba30 bo03 bo04 bo30 bx03 bx04 bx30 bn17) or an unconnected or message-only plain `inlet~` that reads hvcc's ZERO buffer (ba05-08 bo05-08 bx05-08 bn13 bn14), then the own probes f91_cb01..cb16 (crates/pdlang-codegen/testdata/cycbit-cycle91/probes/).
hvfsig-f88_ba03-hvcc: golden/hvcc/hvfsig-f88_ba03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba04-hvcc: golden/hvcc/hvfsig-f88_ba04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba05-hvcc: golden/hvcc/hvfsig-f88_ba05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba06-hvcc: golden/hvcc/hvfsig-f88_ba06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba07-hvcc: golden/hvcc/hvfsig-f88_ba07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba08-hvcc: golden/hvcc/hvfsig-f88_ba08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_ba30-hvcc: golden/hvcc/hvfsig-f88_ba30.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo03-hvcc: golden/hvcc/hvfsig-f88_bo03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo04-hvcc: golden/hvcc/hvfsig-f88_bo04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo05-hvcc: golden/hvcc/hvfsig-f88_bo05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo06-hvcc: golden/hvcc/hvfsig-f88_bo06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo07-hvcc: golden/hvcc/hvfsig-f88_bo07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo08-hvcc: golden/hvcc/hvfsig-f88_bo08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bo30-hvcc: golden/hvcc/hvfsig-f88_bo30.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx03-hvcc: golden/hvcc/hvfsig-f88_bx03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx04-hvcc: golden/hvcc/hvfsig-f88_bx04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx05-hvcc: golden/hvcc/hvfsig-f88_bx05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx06-hvcc: golden/hvcc/hvfsig-f88_bx06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx07-hvcc: golden/hvcc/hvfsig-f88_bx07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx08-hvcc: golden/hvcc/hvfsig-f88_bx08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bx30-hvcc: golden/hvcc/hvfsig-f88_bx30.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn13-hvcc: golden/hvcc/hvfsig-f88_bn13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn14-hvcc: golden/hvcc/hvfsig-f88_bn14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f88_bn17-hvcc: golden/hvcc/hvfsig-f88_bn17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb01-hvcc: golden/hvcc/hvfsig-f91_cb01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb02-hvcc: golden/hvcc/hvfsig-f91_cb02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb03-hvcc: golden/hvcc/hvfsig-f91_cb03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb04-hvcc: golden/hvcc/hvfsig-f91_cb04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb05-hvcc: golden/hvcc/hvfsig-f91_cb05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb06-hvcc: golden/hvcc/hvfsig-f91_cb06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb07-hvcc: golden/hvcc/hvfsig-f91_cb07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb08-hvcc: golden/hvcc/hvfsig-f91_cb08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb09-hvcc: golden/hvcc/hvfsig-f91_cb09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb10-hvcc: golden/hvcc/hvfsig-f91_cb10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb11-hvcc: golden/hvcc/hvfsig-f91_cb11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb12-hvcc: golden/hvcc/hvfsig-f91_cb12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb13-hvcc: golden/hvcc/hvfsig-f91_cb13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb14-hvcc: golden/hvcc/hvfsig-f91_cb14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb15-hvcc: golden/hvcc/hvfsig-f91_cb15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f91_cb16-hvcc: golden/hvcc/hvfsig-f91_cb16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The rows an older ARM `vfma.f32` structural check failed although their audio matched hvcc's: `cos~` of a constant `sig~` (f80_cs18 f80_cs19), `czero~` (f81_cz*), `czero_rev~` (f81_cr*) and a `delread4~` / `vd~` probe (j86b, 5d0d5ee1:harness/testdata/judge-probes-cycle86/probes/).
hvfsig-f80_cs18-hvcc: golden/hvcc/hvfsig-f80_cs18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f80_cs19-hvcc: golden/hvcc/hvfsig-f80_cs19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz01-hvcc: golden/hvcc/hvfsig-f81_cz01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz03-hvcc: golden/hvcc/hvfsig-f81_cz03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz05-hvcc: golden/hvcc/hvfsig-f81_cz05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz07-hvcc: golden/hvcc/hvfsig-f81_cz07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz15-hvcc: golden/hvcc/hvfsig-f81_cz15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cz17-hvcc: golden/hvcc/hvfsig-f81_cz17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr01-hvcc: golden/hvcc/hvfsig-f81_cr01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr03-hvcc: golden/hvcc/hvfsig-f81_cr03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr05-hvcc: golden/hvcc/hvfsig-f81_cr05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr07-hvcc: golden/hvcc/hvfsig-f81_cr07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr08-hvcc: golden/hvcc/hvfsig-f81_cr08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr15-hvcc: golden/hvcc/hvfsig-f81_cr15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f81_cr17-hvcc: golden/hvcc/hvfsig-f81_cr17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-j86b-hvcc: golden/hvcc/hvfsig-j86b.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The batch-1 forms of `+~` / `*~` with an unconnected left inlet, a `foo` argument, no argument and the right inlet unconnected, or non-float messages into the right inlet (f70_add*, f70_mul*), then the own probes f92_bs*, f92_bm*, f92_bz* (crates/pdlang-codegen/testdata/binop-cycle92/probes/).
hvfsig-f70_add13-hvcc: golden/hvcc/hvfsig-f70_add13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add16-hvcc: golden/hvcc/hvfsig-f70_add16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_add20-hvcc: golden/hvcc/hvfsig-f70_add20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul04-hvcc: golden/hvcc/hvfsig-f70_mul04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul13-hvcc: golden/hvcc/hvfsig-f70_mul13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul16-hvcc: golden/hvcc/hvfsig-f70_mul16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f70_mul20-hvcc: golden/hvcc/hvfsig-f70_mul20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs01-hvcc: golden/hvcc/hvfsig-f92_bs01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs02-hvcc: golden/hvcc/hvfsig-f92_bs02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs03-hvcc: golden/hvcc/hvfsig-f92_bs03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs06-hvcc: golden/hvcc/hvfsig-f92_bs06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs07-hvcc: golden/hvcc/hvfsig-f92_bs07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs08-hvcc: golden/hvcc/hvfsig-f92_bs08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs09-hvcc: golden/hvcc/hvfsig-f92_bs09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs10-hvcc: golden/hvcc/hvfsig-f92_bs10.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs11-hvcc: golden/hvcc/hvfsig-f92_bs11.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs12-hvcc: golden/hvcc/hvfsig-f92_bs12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs13-hvcc: golden/hvcc/hvfsig-f92_bs13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs14-hvcc: golden/hvcc/hvfsig-f92_bs14.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs15-hvcc: golden/hvcc/hvfsig-f92_bs15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs16-hvcc: golden/hvcc/hvfsig-f92_bs16.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs17-hvcc: golden/hvcc/hvfsig-f92_bs17.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs18-hvcc: golden/hvcc/hvfsig-f92_bs18.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs19-hvcc: golden/hvcc/hvfsig-f92_bs19.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs20-hvcc: golden/hvcc/hvfsig-f92_bs20.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bs21-hvcc: golden/hvcc/hvfsig-f92_bs21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bm01-hvcc: golden/hvcc/hvfsig-f92_bm01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bm02-hvcc: golden/hvcc/hvfsig-f92_bm02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz04-hvcc: golden/hvcc/hvfsig-f92_bz04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz05-hvcc: golden/hvcc/hvfsig-f92_bz05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz06-hvcc: golden/hvcc/hvfsig-f92_bz06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz07-hvcc: golden/hvcc/hvfsig-f92_bz07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz08-hvcc: golden/hvcc/hvfsig-f92_bz08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f92_bz09-hvcc: golden/hvcc/hvfsig-f92_bz09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# Signal fan-in into `delwrite~` (2 to 6 connections), lowered in hvcc's cascade order (df*: crates/pdlang-codegen/testdata/delfan-cycle95/probes/; f82_dw*, batch 13's form).
hvfsig-df01_osc_noise-hvcc: golden/hvcc/hvfsig-df01_osc_noise.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df02_three_src-hvcc: golden/hvcc/hvfsig-df02_three_src.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df03_order_a-hvcc: golden/hvcc/hvfsig-df03_order_a.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df04_order_b-hvcc: golden/hvcc/hvfsig-df04_order_b.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df05_order_binop-hvcc: golden/hvcc/hvfsig-df05_order_binop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df06_feedback-hvcc: golden/hvcc/hvfsig-df06_feedback.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df07_feedback_noise-hvcc: golden/hvcc/hvfsig-df07_feedback_noise.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df08_two_taps-hvcc: golden/hvcc/hvfsig-df08_two_taps.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df09_two_lines-hvcc: golden/hvcc/hvfsig-df09_two_lines.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df10_six_src-hvcc: golden/hvcc/hvfsig-df10_six_src.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df11_vd_feedback-hvcc: golden/hvcc/hvfsig-df11_vd_feedback.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df12_sub_writer-hvcc: golden/hvcc/hvfsig-df12_sub_writer.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df13_sub_inlet_fanin-hvcc: golden/hvcc/hvfsig-df13_sub_inlet_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df14_sub_outlet_src-hvcc: golden/hvcc/hvfsig-df14_sub_outlet_src.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-df15_sub_feedback-hvcc: golden/hvcc/hvfsig-df15_sub_feedback.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f82_dw15-hvcc: golden/hvcc/hvfsig-f82_dw15.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# Signal `s~` / `r~` / `throw~` / `catch~` beside delay lines, cascades and sends, lowered in hvcc's order (ds*: harness/testdata/delsr-cycle96/probes/; e09_throw_delwrite, e_cascade: harness/testdata/{judge-probes-cycle32,sigbr-cycle38}/herr/).
hvfsig-ds01_s_before_w-hvcc: golden/hvcc/hvfsig-ds01_s_before_w.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds02_s_after_w-hvcc: golden/hvcc/hvfsig-ds02_s_after_w.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds03_r_into_w-hvcc: golden/hvcc/hvfsig-ds03_r_into_w.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds04_r_fanin_w-hvcc: golden/hvcc/hvfsig-ds04_r_fanin_w.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds05_delread_into_s-hvcc: golden/hvcc/hvfsig-ds05_delread_into_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds06_feedback_s-hvcc: golden/hvcc/hvfsig-ds06_feedback_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds07_vd_into_s-hvcc: golden/hvcc/hvfsig-ds07_vd_into_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds08_r_into_vd_time-hvcc: golden/hvcc/hvfsig-ds08_r_into_vd_time.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds09_two_names_chain-hvcc: golden/hvcc/hvfsig-ds09_two_names_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds10_throw_catch_two-hvcc: golden/hvcc/hvfsig-ds10_throw_catch_two.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds11_throw_catch_one-hvcc: golden/hvcc/hvfsig-ds11_throw_catch_one.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds12_sub_both-hvcc: golden/hvcc/hvfsig-ds12_sub_both.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds13_cascade_s-hvcc: golden/hvcc/hvfsig-ds13_cascade_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds15_cloud_like-hvcc: golden/hvcc/hvfsig-ds15_cloud_like.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds16_phaser_like-hvcc: golden/hvcc/hvfsig-ds16_phaser_like.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds17_two_sends-hvcc: golden/hvcc/hvfsig-ds17_two_sends.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds18_alias_vd_time_from_delread-hvcc: golden/hvcc/hvfsig-ds18_alias_vd_time_from_delread.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds19_cascade_r_into_second-hvcc: golden/hvcc/hvfsig-ds19_cascade_r_into_second.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds20_cascade_vd_s-hvcc: golden/hvcc/hvfsig-ds20_cascade_vd_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds21_cross_coupled_s-hvcc: golden/hvcc/hvfsig-ds21_cross_coupled_s.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds22_cascade_throw_catch-hvcc: golden/hvcc/hvfsig-ds22_cascade_throw_catch.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds23_sub_sr_root_delay-hvcc: golden/hvcc/hvfsig-ds23_sub_sr_root_delay.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds25_r_vdtime_feedback-hvcc: golden/hvcc/hvfsig-ds25_r_vdtime_feedback.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds26_var_chain-hvcc: golden/hvcc/hvfsig-ds26_var_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds27_var_chain_names_swapped-hvcc: golden/hvcc/hvfsig-ds27_var_chain_names_swapped.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-ds28_s_fanin-hvcc: golden/hvcc/hvfsig-ds28_s_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-e_cascade-hvcc: golden/hvcc/hvfsig-e_cascade.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-e09_throw_delwrite-hvcc: golden/hvcc/hvfsig-e09_throw_delwrite.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# In-patch run-time routes for the control edges the run-time queue drives: a `snapshot~` into a `sig~` var on a `*~`'s right inlet, a control into `lop~`'s inlet 0 (hp97*: 5d0d5ee1:harness/testdata/hpsig-cycle97/probes/).
hvfsig-hp97b_snap_sig_inpatch-hvcc: golden/hvcc/hvfsig-hp97b_snap_sig_inpatch.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-hp97e_lop_in0_metro-hvcc: golden/hvcc/hvfsig-hp97e_lop_in0_metro.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-hp97f_lop_in0_static-hvcc: golden/hvcc/hvfsig-hp97f_lop_in0_static.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The fused multiply-add shapes of hvcc's reduce before fma_replacement: dead `snapshot~`, dead binop chains, identity binops (f[a-h]*: crates/pdlang-codegen/testdata/fma-cycle98/probes/).
hvfsig-fa01_snap_dead_fanout-hvcc: golden/hvcc/hvfsig-fa01_snap_dead_fanout.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fa02_snap_dead_twice-hvcc: golden/hvcc/hvfsig-fa02_snap_dead_twice.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fa03_snap_read-hvcc: golden/hvcc/hvfsig-fa03_snap_read.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fa04_snap_dead_only-hvcc: golden/hvcc/hvfsig-fa04_snap_dead_only.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fa05_snap_into_vsl-hvcc: golden/hvcc/hvfsig-fa05_snap_into_vsl.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fa06_snap_chain_dead_mul-hvcc: golden/hvcc/hvfsig-fa06_snap_chain_dead_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb01_dead_mul-hvcc: golden/hvcc/hvfsig-fb01_dead_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb02_dead_chain2-hvcc: golden/hvcc/hvfsig-fb02_dead_chain2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb03_dead_mul_two_feeders-hvcc: golden/hvcc/hvfsig-fb03_dead_mul_two_feeders.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb04_dead_mul_only-hvcc: golden/hvcc/hvfsig-fb04_dead_mul_only.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb05_dead_add-hvcc: golden/hvcc/hvfsig-fb05_dead_add.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb06_dead_chain_reversed-hvcc: golden/hvcc/hvfsig-fb06_dead_chain_reversed.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb07_dead_chain_mixed-hvcc: golden/hvcc/hvfsig-fb07_dead_chain_mixed.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb08_dead_late_feeder-hvcc: golden/hvcc/hvfsig-fb08_dead_late_feeder.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb09_dead_dst_ident_then_dead-hvcc: golden/hvcc/hvfsig-fb09_dead_dst_ident_then_dead.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb10_add_then_dead-hvcc: golden/hvcc/hvfsig-fb10_add_then_dead.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fb11_dead_other_binops-hvcc: golden/hvcc/hvfsig-fb11_dead_other_binops.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc01_ident_const0-hvcc: golden/hvcc/hvfsig-fc01_ident_const0.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc02_ident_unconnected-hvcc: golden/hvcc/hvfsig-fc02_ident_unconnected.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc03_ident_into_dac-hvcc: golden/hvcc/hvfsig-fc03_ident_into_dac.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc04_ident_into_mul-hvcc: golden/hvcc/hvfsig-fc04_ident_into_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc05_ident_into_snapshot-hvcc: golden/hvcc/hvfsig-fc05_ident_into_snapshot.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc06_ident_fanout-hvcc: golden/hvcc/hvfsig-fc06_ident_fanout.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc07_ident_chain2-hvcc: golden/hvcc/hvfsig-fc07_ident_chain2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc08_signal_zero-hvcc: golden/hvcc/hvfsig-fc08_signal_zero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc09_ident_dead-hvcc: golden/hvcc/hvfsig-fc09_ident_dead.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc10_ident_sub0-hvcc: golden/hvcc/hvfsig-fc10_ident_sub0.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc11_ident_mul1-hvcc: golden/hvcc/hvfsig-fc11_ident_mul1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc12_ident_div1-hvcc: golden/hvcc/hvfsig-fc12_ident_div1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc13_ident_into_sub_in0-hvcc: golden/hvcc/hvfsig-fc13_ident_into_sub_in0.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fc14_ident_into_sub_in1-hvcc: golden/hvcc/hvfsig-fc14_ident_into_sub_in1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fd01_sub_outlet_mul-hvcc: golden/hvcc/hvfsig-fd01_sub_outlet_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fd02_sub_outlet_mul_snapfile-hvcc: golden/hvcc/hvfsig-fd02_sub_outlet_mul_snapfile.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fe01_three_mul_fanin_snapshot-hvcc: golden/hvcc/hvfsig-fe01_three_mul_fanin_snapshot.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fg01_granular_like-hvcc: golden/hvcc/hvfsig-fg01_granular_like.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fh01_margot_like_sub-hvcc: golden/hvcc/hvfsig-fh01_margot_like_sub.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fh02_flynn_like_sub-hvcc: golden/hvcc/hvfsig-fh02_flynn_like_sub.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-fh03_lfo_gater_like-hvcc: golden/hvcc/hvfsig-fh03_lfo_gater_like.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# `pow~`: a signal, argument or control exponent, fan-in, an unconnected left inlet, a dead `pow~`, a library shape (pw*: crates/pdlang-codegen/testdata/pow-cycle99/probes/).
# pw03, pw08 and pw20 take `snr` (tests/deviations.tsv): hvcc's C calls libm `powf` on each sample with the exponent
# in a signal buffer, while pdlang's constant exponent lets LLVM fold `pow` by 0.5 into `sqrt` and by 2 into a
# multiply, and glibc's `powf` parts from those by an ulp on some samples. pw03's and pw08's WASM_GOLDEN argument:
# there wasm's `powf` parts from glibc's too (it equals pdlang's `sqrt`), so their wasm32 rows are judged against
# hvcc's emcc build (tests/README.md, "Targets").
WASM_GOLDEN.hvfsig-pw03_k_frac := 1
WASM_GOLDEN.hvfsig-pw08_neg_base := 1
hvfsig-pw01_sig_sig-hvcc: golden/hvcc/hvfsig-pw01_sig_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw02_k_int-hvcc: golden/hvcc/hvfsig-pw02_k_int.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw03_k_frac-hvcc: golden/hvcc/hvfsig-pw03_k_frac.out
	snr $@ $^ 174.10
	trace $@ $^
	fma $@ $^

hvfsig-pw04_k_neg-hvcc: golden/hvcc/hvfsig-pw04_k_neg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw05_k_zero-hvcc: golden/hvcc/hvfsig-pw05_k_zero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw06_noarg-hvcc: golden/hvcc/hvfsig-pw06_noarg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw07_symarg-hvcc: golden/hvcc/hvfsig-pw07_symarg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw08_neg_base-hvcc: golden/hvcc/hvfsig-pw08_neg_base.out
	snr $@ $^ 174.73
	trace $@ $^
	fma $@ $^

hvfsig-pw09_zero_base-hvcc: golden/hvcc/hvfsig-pw09_zero_base.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw10_neg_exp_sig-hvcc: golden/hvcc/hvfsig-pw10_neg_exp_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw11_fanin_left-hvcc: golden/hvcc/hvfsig-pw11_fanin_left.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw12_fanin_right-hvcc: golden/hvcc/hvfsig-pw12_fanin_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw13_fanin_both-hvcc: golden/hvcc/hvfsig-pw13_fanin_both.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw14_unconn_left-hvcc: golden/hvcc/hvfsig-pw14_unconn_left.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw15_alone-hvcc: golden/hvcc/hvfsig-pw15_alone.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw16_ctl_right-hvcc: golden/hvcc/hvfsig-pw16_ctl_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw17_ctl_right_timed-hvcc: golden/hvcc/hvfsig-pw17_ctl_right_timed.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw18_arg_ctl_timed-hvcc: golden/hvcc/hvfsig-pw18_arg_ctl_timed.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw19_ctl_left-hvcc: golden/hvcc/hvfsig-pw19_ctl_left.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw20_ctl_symbol-hvcc: golden/hvcc/hvfsig-pw20_ctl_symbol.out
	snr $@ $^ 171.86
	trace $@ $^
	fma $@ $^

hvfsig-pw21_fma_after-hvcc: golden/hvcc/hvfsig-pw21_fma_after.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw22_dead_pow-hvcc: golden/hvcc/hvfsig-pw22_dead_pow.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw23_chain-hvcc: golden/hvcc/hvfsig-pw23_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw24_library_shape-hvcc: golden/hvcc/hvfsig-pw24_library_shape.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw25_subpatch-hvcc: golden/hvcc/hvfsig-pw25_subpatch.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw26_deleted_mul_right-hvcc: golden/hvcc/hvfsig-pw26_deleted_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-pw35_two_args-hvcc: golden/hvcc/hvfsig-pw35_two_args.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# The shapes hvcc's graph really has at the inlets FmPerc, Kick_Drum and Dustbowl were once refused at (f99b_*: crates/pdlang-control/testdata/binsc-cycle99/probes/).
hvfsig-f99b_a03-hvcc: golden/hvcc/hvfsig-f99b_a03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f99b_a04-hvcc: golden/hvcc/hvfsig-f99b_a04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f99b_a05-hvcc: golden/hvcc/hvfsig-f99b_a05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f99b_b02-hvcc: golden/hvcc/hvfsig-f99b_b02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f99b_d01-hvcc: golden/hvcc/hvfsig-f99b_d01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-f99b_e01-hvcc: golden/hvcc/hvfsig-f99b_e01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# A control-only `pd` sub-patch beside root signal objects, each canvas numbered and connected on its own as hvcc does (d3c_*: 5d0d5ee1:harness/testdata/d3-cycle100/probes/; d3c_h01 loads the abstraction d3c_h01sub.pd).
hvfsig-d3c_a00-hvcc: golden/hvcc/hvfsig-d3c_a00.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a01-hvcc: golden/hvcc/hvfsig-d3c_a01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a02-hvcc: golden/hvcc/hvfsig-d3c_a02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a03-hvcc: golden/hvcc/hvfsig-d3c_a03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a04-hvcc: golden/hvcc/hvfsig-d3c_a04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a05-hvcc: golden/hvcc/hvfsig-d3c_a05.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a06-hvcc: golden/hvcc/hvfsig-d3c_a06.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a07-hvcc: golden/hvcc/hvfsig-d3c_a07.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a08-hvcc: golden/hvcc/hvfsig-d3c_a08.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_a09-hvcc: golden/hvcc/hvfsig-d3c_a09.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_b01-hvcc: golden/hvcc/hvfsig-d3c_b01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_b02-hvcc: golden/hvcc/hvfsig-d3c_b02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_b03-hvcc: golden/hvcc/hvfsig-d3c_b03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_b04-hvcc: golden/hvcc/hvfsig-d3c_b04.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_g01-hvcc: golden/hvcc/hvfsig-d3c_g01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_g02-hvcc: golden/hvcc/hvfsig-d3c_g02.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_g03-hvcc: golden/hvcc/hvfsig-d3c_g03.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-d3c_h01-hvcc: golden/hvcc/hvfsig-d3c_h01.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# Value-GUI receives and `delay` arguments on the run-time queue, with no host message: the patches compile and their output equals hvcc's (q100*: 844c83ab:harness/testdata/qin-cycle100/probes/; their host-message rows are hvfpar-q100*).
hvfsig-q100a_delay_extra_args-hvcc: golden/hvcc/hvfsig-q100a_delay_extra_args.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-q100b_delay_numeric_extras-hvcc: golden/hvcc/hvfsig-q100b_delay_numeric_extras.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-q100c_hsl_recv_into_binop-hvcc: golden/hvcc/hvfsig-q100c_hsl_recv_into_binop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-q100d_vsl_recv_osc_freq-hvcc: golden/hvcc/hvfsig-q100d_vsl_recv_osc_freq.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-q100e_nbx_hradio_recv_sig-hvcc: golden/hvcc/hvfsig-q100e_nbx_hradio_recv_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-q100f_hsl_dollar0_names-hvcc: golden/hvcc/hvfsig-q100f_hsl_dollar0_names.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# Sub-canvases holding arrays, `#X coords` or a `graph` restore, flattened as hvcc does (s101_*: crates/pdlang-front/testdata/sublets-cycle101/probes/; s101_e loads the abstraction s101e_abs.pd, s101_f s101f_sig.pd and s101f_vol.pd).
hvfsig-s101_a-hvcc: golden/hvcc/hvfsig-s101_a.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-s101_b-hvcc: golden/hvcc/hvfsig-s101_b.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-s101_c-hvcc: golden/hvcc/hvfsig-s101_c.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-s101_d-hvcc: golden/hvcc/hvfsig-s101_d.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-s101_e-hvcc: golden/hvcc/hvfsig-s101_e.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

hvfsig-s101_f-hvcc: golden/hvcc/hvfsig-s101_f.out
	exact $@ $^
	trace $@ $^
	fma $@ $^
