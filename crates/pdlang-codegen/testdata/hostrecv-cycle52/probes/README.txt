Cycle 52 (w1-hostrecv) probes. Goldens HAND-WRITTEN from the quoted hvcc code (hvcc_quotes.txt) BEFORE any run.
Blocks are 1024 samples at 48 kHz (21.333 ms), as tests/src/test_control.c [S12].
 p52a  (1 block)  a host-less `r nobody` beside a live `s bus` / `r bus`: B never fires; t b b right-to-left: C then A.
 p52b  (1 block)  hsl with send g_s and a receive name knob_r that has no sender (D102: kept, never fires), a tgl whose
                  receive tg_r has no sender: H (the GUI outlet edge) then G (the generated send, after the connects).
 p52c  (3 blocks) `list store` `send foo` at t=0 (block 1) and at 30 ms (block 2, from a del): each reaches `r foo` at the
                  START of the next block, stamped with the start of the block it was sent in [S7 S8 S11]: F 7 8 @ 0 after
                  P 9 @ 0; P after @ 30 BEFORE F 5 8 @ 21.333 (non-monotonic timestamps, as hvcc prints them).
 p52d  (2 blocks) `symbol foo` -> `send $1` (a HASH name, cVar_init_s) -> `list store`: both `r foo` (file order =
                  instance order = priority order [R3]) print 1 2 3; `r bar` host-less (warning, never fires).
 n52   NEGATIVE: p52c's patch with a golden that delivers the send IMMEDIATELY (same block, send-time stamps): must be
       rejected.
retired/ (corpus-errors rows retired; goldens = what hvcc prints by the quoted code):
 r51_04  vsl receive knob_in with no sender -> print: never fires (empty).   e05  `list store` `send foo` with no `r foo`: nothing.
 e02  `r foo` (no sender) -> print fromhost: never fires; the loadbang msg 1 -> print fromhost: `fromhost: 1`.
 p52e  (11 blocks) test-list_store2.pd with its three right-inlet SYMBOL lists made numeric (`4 5 6 99 7`, `21 22 23 24`,
       `list 31 32 33 34`), so no symbol copied in by the right inlet is kept by a rebuild (B43: hvcc's own emcc build
       prints garbage for the original). Golden = hvcc's test-list_store2 golden with the same substitution, applying
       cList_trim / cList_untrim (a leading `list` is trimmed on the way in; untrim adds `list` only before a SYMBOL).
