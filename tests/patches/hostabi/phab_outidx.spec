# Host sends to an output entry's descriptor index (`s hab_out @hv_param`), each answered 0, between floats into a
# receive that prints and feeds that send.
r: obj r hab_in @hv_param @20,20
p: obj print hab @20,60
s: obj s hab_out @hv_param @120,60
r -> p
r -> s
