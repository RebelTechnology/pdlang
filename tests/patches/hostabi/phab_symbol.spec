# A plain receive into [symbol], printed; a second receive bangs it to output the stored symbol again.
r: obj r hab_in @hv_param @20,20
k: obj r hab_bang @hv_param @120,20
s: obj symbol @20,60
p: obj print sym @20,100
r -> s
k -> s
s -> p
