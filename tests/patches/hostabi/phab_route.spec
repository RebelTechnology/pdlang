# A plain receive into [route set foo]: each outlet printed (the rest of the message after the matched atom).
r: obj r hab_in @hv_param @20,20
rt: obj route set foo @20,60
a: obj print set @20,100
b: obj print foo @120,100
c: obj print other @220,100
r -> rt
rt:0 -> a
rt:1 -> b
rt:2 -> c
