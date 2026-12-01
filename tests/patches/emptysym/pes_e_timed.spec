# A bare [symbol( behind a [del 1] whose only consumers are a [print], directly and through [t a] (the timed static
# schedule): Pd prints `symbol ` with the empty symbol both times.
lb: obj loadbang @10,10
dl: obj del 1 @10,40
m1: msg symbol @10,80
p1: obj print P @10,110
ta: obj t a @100,110
p2: obj print E @100,140
lb -> dl
dl -> m1
m1 -> p1
m1 -> ta
ta -> p2
c: obj osc~ 440 @10,300
g: obj *~ 0.1 @10,330
d: obj dac~ @10,360
c -> g
g -> d
g -> d:1
