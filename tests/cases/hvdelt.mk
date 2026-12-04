# hvcc mode's run-time delay time of `delread~` (inlet 0, hvcc's libs/pd/delread~.pd): a float stores the ms, reads
# the table's write head `H` (`__tabhead`, the head after the last write: the line's size right at a wrap), re-seeks
# `__tabread~f` to `H - max(ms * (sr / 1000), 1)` (a negative value wraps from the table's end; HV_N_SIMD is 1 in
# the parity build) and re-arms two `__delay` timers that wrap the read head at the table's end; docs/HVCC-SCOPE.md,
# "Delay time messages". A loadbang message (hvdt_e72a, hvdt_two_readers' second reader), a host parameter
# (hvdt_e97m, with its events) and a metro chain: a ramp of fractional delays (hvdt_ramp_metro), 0 ms, a negative
# and a sub-sample delay (hvdt_zero_neg), delays at and past the line (hvdt_past_line), fractional delays sent at the
# write head's wrap (hvdt_wrap_edge) and two readers of one line, one in its writer's feedback loop
# (hvdt_two_readers). Each row's audio is exact vs hvcc's own render and its trace line-exact; every -hvcc row
# against hvcc's golden also runs on wasm32 and thumbv7em (the derived rows).

hvdt_e72a_ctl_float_into_delread-hvcc: golden/hvcc/hvdt_e72a_ctl_float_into_delread.out
	exact $@ $^
	trace $@ $^

hvdt_e97m_delread_time_host-hvcc: golden/hvcc/hvdt_e97m_delread_time_host.out
	exact $@ $^
	trace $@ $^

hvdt_ramp_metro-hvcc: golden/hvcc/hvdt_ramp_metro.out
	exact $@ $^
	trace $@ $^

hvdt_zero_neg-hvcc: golden/hvcc/hvdt_zero_neg.out
	exact $@ $^
	trace $@ $^

hvdt_past_line-hvcc: golden/hvcc/hvdt_past_line.out
	exact $@ $^
	trace $@ $^

hvdt_wrap_edge-hvcc: golden/hvcc/hvdt_wrap_edge.out
	exact $@ $^
	trace $@ $^

hvdt_two_readers-hvcc: golden/hvcc/hvdt_two_readers.out
	exact $@ $^
	trace $@ $^
