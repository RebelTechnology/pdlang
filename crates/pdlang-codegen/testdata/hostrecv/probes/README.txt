Host-receive probe. Its golden is written from the quoted hvcc code (../hvcc_quotes.txt, labels [S..]).
Blocks are 1024 samples at 48 kHz (21.333 ms), as tests/src/test_control.c [S12].
 p52c  (3 blocks) `list store` `send foo` at t=0 (block 1) and at 30 ms (block 2, from a del): each reaches `r foo` at the
                  START of the next block, stamped with the start of the block it was sent in [S7 S8 S11]: F 7 8 @ 0 after
                  P 9 @ 0; P after @ 30 BEFORE F 5 8 @ 21.333 (non-monotonic timestamps, as hvcc prints them).
                  Read by src/lower/timed_delivery_tests.rs and src/lower/pdprint_tests.rs.
