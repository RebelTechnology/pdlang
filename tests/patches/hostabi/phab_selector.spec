# Selector messages from the host into a message box: `set` replaces its contents, a bang then sends them; and
# the receive printed straight.
r: obj r hab_in @hv_param @20,20
k: obj r hab_bang @hv_param @120,20
m: msg empty @20,60
p: obj print msg @20,100
q: obj print in @220,60
r -> m
k -> m
m -> p
r -> q
