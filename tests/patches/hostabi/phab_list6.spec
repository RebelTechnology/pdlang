# A plain receive printed and into [unpack f f f f f f] (each outlet printed): 6-atom lists.
r: obj r hab_in @hv_param @20,20
p: obj print all @220,60
u: obj unpack f f f f f f @20,60
a: obj print u0 @20,100
b: obj print u1 @70,120
c: obj print u2 @120,140
d: obj print u3 @170,160
e: obj print u4 @220,180
f: obj print u5 @270,200
r -> p
r -> u
u:0 -> a
u:1 -> b
u:2 -> c
u:3 -> d
u:4 -> e
u:5 -> f
