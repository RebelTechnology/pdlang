# Pd's empty symbol from a bare [symbol( at load: print, list trim, list length, unpack s, [symbol] then bang,
# route symbol, a list holding it.
lb: obj loadbang @10,10
t: obj t b b b b b b b @10,40
m1: msg symbol @10,80
p1: obj print P @10,110
m2: msg symbol @100,80
lt: obj list trim @100,110
p2: obj print T @100,140
m3: msg symbol @200,80
ll: obj list length @200,110
p3: obj print N @200,140
m4: msg symbol @300,80
up: obj unpack s f @300,110
p4: obj print U @300,140
m5: msg symbol @400,80
sy: obj symbol @400,110
p5: obj print S @400,170
m6: msg symbol @500,80
rt: obj route symbol @500,110
p6: obj print R @500,140
p7: obj print X @560,140
m7: msg list a \$1 @600,50
m8: msg symbol @600,20
p8: obj print L @600,110
lb -> dl
dl -> t
t:6 -> m1
m1 -> p1
t:5 -> m2
m2 -> lt
lt -> p2
t:4 -> m3
m3 -> ll
ll -> p3
t:3 -> m4
m4 -> up
up -> p4
t:2 -> m5
m5 -> sy
sy -> p5
t:1 -> m6
m6 -> rt
rt -> p6
rt:1 -> p7
t:0 -> m8
m8 -> m7
m7 -> p8
c: obj osc~ 440 @10,300
g: obj *~ 0.1 @10,330
d: obj dac~ @10,360
c -> g
g -> d
g -> d:1
dl: obj del 1 @10,25
