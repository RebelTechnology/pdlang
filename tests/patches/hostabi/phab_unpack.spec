# A plain receive into [unpack s f]: both outlets printed.
r: obj r hab_in @hv_param @20,20
u: obj unpack s f @20,60
a: obj print s @20,100
b: obj print f @120,100
r -> u
u:0 -> a
u:1 -> b
