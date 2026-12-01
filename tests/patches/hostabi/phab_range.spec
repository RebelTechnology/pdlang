# Host sends to descriptor indices out of range (the entry count, past it, negative), each answered 0, between floats
# into a plain receive that prints.
r: obj r hab_in @hv_param @20,20
p: obj print hab @20,60
r -> p
