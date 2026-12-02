# `symbol S` from the host into `[symbol]` and `[print]`, for a symbol the patch knows: the loadbang stores `foo`
# in the `[symbol]`'s right inlet (no output), so `foo` is in the plan's symbol table. A third receive feeds `[+ 1]`,
# which has no symbol method.
r: obj r h3s @hv_param @20,20
s: obj symbol @20,100
p: obj print sym @20,140
lb: obj loadbang @120,20
m: msg symbol foo @120,60
r2: obj r h3p @hv_param @220,20
p2: obj print p @220,60
r3: obj r h3k @hv_param @320,20
a: obj + 1 @320,60
p3: obj print k @320,100
r -> s
lb -> m
m -> s:1
s -> p
r2 -> p2
r3 -> a
a -> p3
