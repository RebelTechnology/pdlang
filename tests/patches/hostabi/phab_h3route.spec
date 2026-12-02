# Selector messages from the host into `[route set foo]`: a lone selector and selectors with floats, each outlet
# printed; a float goes to the reject outlet.
r: obj r h3r @hv_param @20,20
rt: obj route set foo @20,60
a: obj print set @20,100
b: obj print foo @120,100
c: obj print other @220,100
r -> rt
rt:0 -> a
rt:1 -> b
rt:2 -> c
