# Every msg-event shape into a plain receive that prints: bang, float, symbol, a list, selectors.
r: obj r hab_in @hv_param @20,20
p: obj print hab @20,60
r -> p
