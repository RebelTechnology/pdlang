# hvcc-mode probes of user abstractions, vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md):
# two instances of one abstraction with `$0`-local sends, `$N` arguments through two nesting levels (a missing one a
# symbol), an abstraction `mtof.pd` that shadows the built-in, and `declare -path` order with a `$0` value. A family of
# its own because its folder holds that `mtof.pd`, which would shadow `mtof` for every other probe beside it
# (cases/ctlprobe.mk's). The abstractions keep their names (the patches name them), as do the folders `a/` and `b/`
# the `declare -path` probe searches. Every row's trace is line-exact and its audio exact, each also on wasm32 and
# thumbv7em (the derived rows); each golden's trace equals the probe's hand-written trace over the 1024 frames it
# covered.

ctlabs-p48a_two_instances_dollar0_local-hvcc: golden/hvcc/ctlabs-p48a_two_instances_dollar0_local.out
	exact $@ $^
	trace $@ $^

ctlabs-p48b_nested_dollar2_symbol_missing-hvcc: golden/hvcc/ctlabs-p48b_nested_dollar2_symbol_missing.out
	exact $@ $^
	trace $@ $^

ctlabs-p48c_shadow_builtin_mtof-hvcc: golden/hvcc/ctlabs-p48c_shadow_builtin_mtof.out
	exact $@ $^
	trace $@ $^

ctlabs-p48d_declare_order_dollar0_value-hvcc: golden/hvcc/ctlabs-p48d_declare_order_dollar0_value.out
	exact $@ $^
	trace $@ $^
