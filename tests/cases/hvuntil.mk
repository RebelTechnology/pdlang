# Counted `until` loops a host starts in hvcc mode (docs/DESIGN-control-runtime.md section 100.5). hvcc mode expands
# `until` into hvcc's `libs/pd/until.pd`, whose counter re-enters with a run-time float; the run-time queue builds it
# as one counted loop. Each patch's `[r go @hv_param 0 1 0]` (the only receives hvcc's build takes host events into)
# takes bangs and floats from the host into a `[4(` -> `[until]`: hvuntil-plain prints each of the loop's bangs,
# hvuntil-fctr counts them with `[f]` x `[+ 1]` (the count goes on across sends), hvuntil-delonly runs the same
# counter beside a `[delay 10]` the loop's bangs restart (one print 10 ms after each send's last bang; a send 256
# frames after another restarts it before it fires). The rows are judged against hvcc's own C (golden/hvcc/), exact
# and trace line-exact. hvuntil-pipe: the counter's output goes into a `[pipe 10]`, whose pending messages pdlang
# cannot bound in a loop: hvcc mode refuses it with the pd modes' text (msgloop-pipe's).

hvuntil-plain-hvcc: golden/hvcc/hvuntil-plain.out
	exact $@ $^
	trace $@ $^

hvuntil-fctr-hvcc: golden/hvcc/hvuntil-fctr.out
	exact $@ $^
	trace $@ $^

hvuntil-delonly-hvcc: golden/hvcc/hvuntil-delonly.out
	exact $@ $^
	trace $@ $^

hvuntil-pipe-hvcc:
	refused $@ $^ 'a counted loop'
	refused $@ $^ 'body sends into a box whose pending messages (a `pipe`, `delay` or `metro`) or state pdlang cannot bound in a loop: it bounds how many messages each `delay`, `pipe` or `metro` keeps pending only outside a loop'
