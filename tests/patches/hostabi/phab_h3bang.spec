# A bang and floats into a plain `@hv_param` receive (no `@hv_event`), printed, and through `[f 7]`, whose bang
# outputs the float it holds.
r: obj r h3b @hv_param @20,20
p: obj print b @20,60
f: obj f 7 @120,60
q: obj print f @120,100
r -> p
r -> f
f -> q
