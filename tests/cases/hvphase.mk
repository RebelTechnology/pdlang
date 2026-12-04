# hvcc mode's phase inlet of `osc~` / `phasor~` (inlet 1, hvcc's `sPhasor_onMessage` / `sPhasor_k_onMessage`): a
# float wrapped by `while (p < 0.0f) p += 1.0f; while (p > 1.0f) p -= 1.0f;`, then `(hv_uint32_t)(p * 2^32)`. A
# constant on the static loadbang schedule (hvph_e12) and on the run-time queue (hvph_one), a value only known at run
# time from a host parameter, a host receive or an in-patch metro counter, into a k-rate `phasor~` / `osc~` and into a
# signal-frequency `osc~` (hvph_neg). Where hvcc's C is undefined pdlang sets phase 0 (docs/HVCC-SCOPE.md, "Phase
# messages"): a wrap that ends at exactly 1.0 (hvph_one, hvph_gt1's 7, hvph_r59_01's and hvph_c95n's 1), a NaN
# (hvph_nan: inf - inf), a |p| >= 2^24 whose loops end (hvph_large: +-2^24, +-(2^24 + 2)); hvcc's native build gives
# 0 there too, so those rows are exact vs hvcc's golden. hvcc's emcc build saturates that conversion to 0xffffffff
# instead (a phasor~ then outputs 1 - 2^-23 where the native build outputs 0), so `golden-wasm-check` fails on the
# goldens of the rows with a wrap that ends at 1.0 (all but hvph_e93, hvph_metro and hvph_nan); pdlang's wasm32 build
# follows the native golden. Every -hvcc row against hvcc's golden also runs on wasm32 and thumbv7em (the derived rows). hvph_inf sends an infinity and a |p| >= 2^24 on which hvcc's loops never end, so
# hvcc renders no golden for it: its row judges that it compiles (and renders without a hang). hvph_e93's plain
# receive into the phase inlet takes no host event on hvcc's side (only `@hv_param` / `@hv_event` receives do): its
# row is built with it exposed, as every hvcc parity build exposes it, and holds that it compiles and renders as hvcc.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
RECEIVE_ALL.hvph_e93_hostr_osc_phase := 1

hvph_e12_osc_phase_one-hvcc: golden/hvcc/hvph_e12_osc_phase_one.out
	exact $@ $^
	trace $@ $^

hvph_r59_01_param_to_osc_phase-hvcc: golden/hvcc/hvph_r59_01_param_to_osc_phase.out
	exact $@ $^
	trace $@ $^

hvph_e93_hostr_osc_phase-hvcc: golden/hvcc/hvph_e93_hostr_osc_phase.out
	exact $@ $^
	trace $@ $^

hvph_c95n_runtime_phase-hvcc: golden/hvcc/hvph_c95n_runtime_phase.out
	exact $@ $^
	trace $@ $^

hvph_neg_phase-hvcc: golden/hvcc/hvph_neg_phase.out
	exact $@ $^
	trace $@ $^

hvph_gt1_phase-hvcc: golden/hvcc/hvph_gt1_phase.out
	exact $@ $^
	trace $@ $^

hvph_one_phase-hvcc: golden/hvcc/hvph_one_phase.out
	exact $@ $^
	trace $@ $^

hvph_metro_phase-hvcc: golden/hvcc/hvph_metro_phase.out
	exact $@ $^
	trace $@ $^

hvph_nan_phase-hvcc: golden/hvcc/hvph_nan_phase.out
	exact $@ $^
	trace $@ $^

hvph_large_phase-hvcc: golden/hvcc/hvph_large_phase.out
	exact $@ $^
	trace $@ $^

hvph_inf_phase-hvcc:
	compiles $@ $^
