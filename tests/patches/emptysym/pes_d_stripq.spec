# pes_c behind a [del 1] (the run-time queue): a [symbol] with no argument banged, a selector stripped to a bare
# `symbol` by [route] or [list trim], a bare [symbol( through [s]/[r] and [t a], and [list] / [list append] taking
# the empty symbol.
lb: obj loadbang @10,10
dl: obj del 1 @10,25
t: obj t b b b b b b b @10,40
sy: obj symbol @10,80
p1: obj print A @10,110
ln1: obj list length @60,110
p1n: obj print AN @60,140
m2: msg foo symbol @120,80
rt: obj route foo @120,110
p2: obj print B @120,140
m3: msg list symbol @220,80
lt: obj list trim @220,110
p3: obj print C @220,140
m4: msg symbol @320,80
sn: obj s pes_d_bus @320,110
rc: obj r pes_d_bus @320,140
p4: obj print D @320,170
m5: msg symbol @420,80
ta: obj t a @420,110
p5: obj print E @420,140
m8: msg symbol @720,80
la: obj list @720,110
p8: obj print H @720,140
m9: msg symbol @820,80
lap: obj list append x @820,110
p9: obj print I @820,140
lb -> dl
dl -> t
t:6 -> sy
sy -> p1
sy -> ln1
ln1 -> p1n
t:5 -> m2
m2 -> rt
rt -> p2
t:4 -> m3
m3 -> lt
lt -> p3
t:3 -> m4
m4 -> sn
rc -> p4
t:2 -> m5
m5 -> ta
ta -> p5
t:1 -> m8
m8 -> la
la -> p8
t:0 -> m9
m9 -> lap
lap -> p9
c: obj osc~ 440 @10,300
g: obj *~ 0.1 @10,330
d: obj dac~ @10,360
c -> g
g -> d
g -> d:1
