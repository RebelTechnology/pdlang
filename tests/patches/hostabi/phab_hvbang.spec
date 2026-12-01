# hvcc only: a message with a bang element among others, and delayed msg events, into a plain receive that prints.
r: obj r hab_in @hv_param @20,20
p: obj print hab @20,60
r -> p
