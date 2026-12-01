# The control expr with every transcendental function Pd's expr has, and the control maths
# objects, on a counter a metro steps every millisecond (values in [1.1, 5.1)). Each box feeds a
# sig~ of its own, so no result is overwritten by another in the same logical time (a dead
# result's import call would be removed).
lb: obj loadbang
met: obj metro 1
cnt: obj f
inc: obj + 1
md: obj mod 400
dv: obj / 100
of: obj + 1.1
ea: obj expr exp($f1) + log($f1) + ln($f1) + log10($f1) + pow($f1 \, 1.5) + sin($f1) + cos($f1) + tan($f1)
eb: obj expr asin($f1 * 0.19) + acos($f1 * 0.19) + atan($f1) + atan2($f1 \, 2) + sinh($f1) + cosh($f1) + tanh($f1)
ec: obj expr asinh($f1) + acosh($f1) + atanh($f1 * 0.19) + cbrt($f1) + erf($f1 * 0.3) + erfc($f1 * 0.3) + expm1($f1) + log1p($f1)
mtof: obj mtof
ftom: obj ftom
dbr: obj dbtorms
rdb: obj rmstodb
dbp: obj dbtopow
pdb: obj powtodb
si: obj sin
co: obj cos
ta: obj tan
at: obj atan
a2: obj atan2 2
ex: obj exp
lg: obj log
pw: obj pow 1.5
s_ea: obj sig~
s_eb: obj sig~
s_ec: obj sig~
s_mtof: obj sig~
s_ftom: obj sig~
s_dbr: obj sig~
s_rdb: obj sig~
s_dbp: obj sig~
s_pdb: obj sig~
s_si: obj sig~
s_co: obj sig~
s_ta: obj sig~
s_at: obj sig~
s_a2: obj sig~
s_ex: obj sig~
s_lg: obj sig~
s_pw: obj sig~
m: obj *~ 0.001
out: obj dac~
lb -> met
met -> cnt
cnt -> inc
inc -> md
md -> cnt:1
cnt -> dv
dv -> of
of -> ea
of -> eb
of -> ec
of -> mtof
of -> ftom
of -> dbr
of -> rdb
of -> dbp
of -> pdb
of -> si
of -> co
of -> ta
of -> at
of -> a2
of -> ex
of -> lg
of -> pw
ea -> s_ea
eb -> s_eb
ec -> s_ec
mtof -> s_mtof
ftom -> s_ftom
dbr -> s_dbr
rdb -> s_rdb
dbp -> s_dbp
pdb -> s_pdb
si -> s_si
co -> s_co
ta -> s_ta
at -> s_at
a2 -> s_a2
ex -> s_ex
lg -> s_lg
pw -> s_pw
s_ea -> m
s_eb -> m
s_ec -> m
s_mtof -> m
s_ftom -> m
s_dbr -> m
s_rdb -> m
s_dbp -> m
s_pdb -> m
s_si -> m
s_co -> m
s_ta -> m
s_at -> m
s_a2 -> m
s_ex -> m
s_lg -> m
s_pw -> m
m -> out:0
m -> out:1
