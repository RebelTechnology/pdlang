# Control objects (print traces). Same row form as signal.mk.

route-sym-libpd route-sym-pdlang: golden/libpd/route-sym.out
	trace $@ $^

metro-count-libpd metro-count-pdlang: golden/libpd/metro-count.out
	trace $@ $^
