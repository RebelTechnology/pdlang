# The compliance test suite (prototype)

For contributors: users of the compiler do not need it. Runs in the CI image (`ci/container.sh run`), which has
libpd at `/opt/libpd`, a C compiler and Python 3.

    make -C tests check PDLANG=<path to pdlang> [-j N]

builds the goldens and the patches it needs, runs every check and reports each FAIL with its margin. Other targets:
`golden`, `golden-check` (render every golden twice and compare), `validate` (cases.mk against deviations.tsv and
`checks/`), `try ROW=<row> CHECK="<check> [args]" [GOLDEN=<file>]` (one check on one row, printed, nothing
recorded) and `clean`. Everything built, goldens included, goes to `tests/build/` (not tracked).

- `cases.mk`: the rows. One rule per patch and mode; the target is `<patch>-<mode>` (mode `libpd`, `pdlang` or
  `hvcc`), the prerequisites are pdlang's output and the golden, and each recipe line is one check with its
  threshold. The thresholds live here and nowhere else.
- `deviations.tsv`: every check below exact (`exact`, `trace`), with its reason. `make validate` fails on a missing
  or a stale line.
- `checks/`: the checks, one script each, standard library only. A check measures, compares with the threshold it is
  given and writes `build/results/<row>.<check>`; it exits 0 on a FAIL so the other checks still run.
- `patches/`: the test patches. `host.c` runs a compiled patch; `oracle/libpd_render.c` renders the goldens.
