# The compliance test suite (prototype)

For contributors: users of the compiler do not need it. Runs in the CI image (`ci/container.sh run`), which has
libpd at `/opt/libpd`, a C compiler and Python 3.

    make -C tests check PDLANG=<path to pdlang> [-j N]

builds the goldens and the patches it needs, runs every check and reports each FAIL with its margin. Other targets:
`golden` (each golden is rendered twice when it is made, by `golden` or `check`, and kept only if the two renders
are identical), `golden-check` (manual: render every existing golden again and compare, e.g. after a CI image
change), `validate` (cases/*.mk against deviations.tsv and
`checks/`), `try ROW=<row> CHECK="<check> [args]" [GOLDEN=<file>]` (one check on one row, printed, nothing
recorded), `coverage` (behaviour and code coverage, each with an 80% target), `clean` and `realclean`. Builds and results go to `tests/build/`, goldens to `tests/golden/`;
neither is tracked; `make clean` keeps the goldens, `make realclean` removes them too.

- `cases/*.mk`: the rows, one file per object family. One rule per patch; its targets are `<patch>-<mode>` for each
  mode (`libpd`, `pdlang`, `hvcc`) the checks apply to, its prerequisite is the golden, and each recipe line is one
  check with its threshold. A mode that needs other checks (a deviation) gets its own rule for that patch. The
  thresholds live here and nowhere else.
- `deviations.tsv`: every check below exact (`exact`, `trace`), with its reason. `make validate` fails on a missing
  or a stale line.
- `checks/`: the checks, one script each, standard library only. A check measures, compares with the threshold it is
  given and writes `build/results/<row>.<check>`; it exits 0 on a FAIL so the other checks still run.
- `patches/`: the test patches. `host.c` runs a compiled patch; `oracle/libpd_render.c` renders the goldens.
