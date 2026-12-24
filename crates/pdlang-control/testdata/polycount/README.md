# poly.pd's counting loop (`pd count`) as standalone probes

The probes (written by a generator script kept outside this repository): libs/pd/poly.pd's `pd count`
sub-patch (verbatim) fed by message boxes or a host parameter (`r cnt @hv_param`), its output into a `print C`, a `sig~`,
or both. Each `*_print` probe has a `.golden.txt` (hvcc's trace: `C: 0` .. `C: N-1`, the right `t f f` outlet first, one
line per count), and the host-fed `pc223h_host_print` its `.events.txt`; `crates/pdlang-control/src/control/qloop_real_tests.rs`
reads them.

The run-time queue builds the counting loop on every real build, gated to the widened counting-loop shape
(`docs/HVCC-SCOPE.md` section 5, point 5): the host-fed probes build a `QStmt::Loop`, and the static probes take the
load-time schedule.

| probe | feed | sink | hvcc mode today |
|---|---|---|---|
| `pc223a_n0_print`, `b_n1_print`, `d_twice_print` (8 then 3) | load | print | passes (the static schedule simulates the finite recursion), line-exact |
| `pc223c_n8_print` | load | print | passes |
| `pc223e_n8_sig`, `f_twice_sig`, `g_n8_both` | load | `sig~` (and print) | passes: the static schedule models the `spigot` that reaches the `sig~` (its lifted value classes); rows of `tests/corpus/corpus.txt`, and `pc223g`'s trace is line-exact |
| `pc223h_host_print` | host param | print | builds and is gated (trace line-exact vs hvcc) |
| `pc223i_host_sig` | host param | `sig~` | builds (compiles; not gated, no print to trace) |

The six trace rows (`pc223a`-`d`, `pc223g` and `pc223h`) are gated vs hvcc as the compliance suite's rows
`hvctl-pc223*` (`tests/cases/hvctl.mk`, their patches in `tests/patches/hvctl/`). `pc223e`/`f` have no print to trace: their audio is gated as rows of
`tests/corpus/corpus.txt` (with `pc223g`); `pc223i` compiles but has no print to trace, so its future audio gating is tracked
by the backlog.
