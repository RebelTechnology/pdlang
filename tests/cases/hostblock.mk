# Host blocks other than 64: a unit patch's `pdlang_process` called with any `n` (docs/STATE-ABI.md "Calls of any
# length"). This family writes no row: its rows are derived (tools/cases.py host_block_rows) from the HOST_BLOCKS
# arguments of the other row files, each a list of host blocks (37 32 480). `HOST_BLOCKS.blockunit` (cases/blockunit.mk)
# derives `<row>-hb<N>` from every libpd / pdlang row of cases/blockunit.mk whose patch has no host events; each other
# one, in its patch's row file, from the rows of one patch: a region (region-sendrecv-cur-2048-4), an overlap
# (pov_osc_512_2), a C external unit (p252f_series, two bob~), an adc~ beside a region (pmorf_g_adcclip) and host events
# (p243k_hostfreq). A derived row renders with tests/host.c --block N and keeps its row's checks; its golden is its
# row's (Pd's samples do not depend on the host block without input or events), or for an adc~ or host-event patch Pd's
# buffered render at that host block (golden/libpd-hb<N>[-in]/<patch>.out, tests/oracle/libpd_render.c --host-block N
# [--in]).
