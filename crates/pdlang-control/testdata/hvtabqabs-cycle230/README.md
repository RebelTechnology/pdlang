# A control `tabwrite` / `tabread` of a table in another canvas than its access (hvcc mode)

`gen_probes.py OUTDIR` writes the abstractions, each probe's `.pd` and its `.events.txt` (committed in `probes/`).
Each `.golden.txt` is hvcc's own trace: `param_vectors` printed it from hvcc's native build (`HV_SIMD_NONE`) and the
emcc build, the two agreed line by line, and each line was read against the events (hvcc's `cTabwrite` / `cTabread`
rules, as in `hvtabq-cycle229`).

## `$0-` tables inside an abstraction (`hq230a`-`e`)

The abstraction `p230abs_tab` declares `table $0-t $1`, writes it with `tabwrite $0-t` (inlets value and index) and
reads it with `tabread $0-t` (read-index inlet, outlet); `p230abs_ctr` does the same from a `metro` counter inside it.
The loader gives each instance its own `$0`, so each instance's table has its own name.

| probe | what it pins (hvcc's behaviour) |
|---|---|
| `hq230a_write_read` | one instance: a read before any write is 0; write 42 at index 3, read it back |
| `hq230b_unwritten` | an index never written reads the declared value 0; a written one the new value |
| `hq230c_host_fed` | host-fed value and index: two indices, an overwrite, a write index of 20 dropped (the next write lands on the old index), clamped reads |
| `hq230d_metro_counter` | a `metro` counter inside the abstraction writes `tab[c] = 10 c + 1` and reads it every tick |
| `hq230e_two_instances` | two instances write different values at the same index; each reads only its own table |

## The table and its accesses in different canvases (`hq230g_*`)

hvcc takes a table as one public name whichever canvas holds the `table`, `tabwrite` and `tabread` boxes: on each of
these shapes its native and emcc builds print the same trace, which is the golden. The run-time queue keys the table's
cells by its resolved name, so an access from any canvas reaches the same cells. Every probe has host `wv` (value), `wi`
(write index) and `rd` (read index) inputs and prints the value read as `R`.

| probe | shape | what it pins |
|---|---|---|
| `hq230g_a_top_table_sub_access` | (a) the top patch declares `table tq 4`; its `pd sub` holds `tabwrite tq` and `tabread tq` | a read before a write is 0; write, read back, overwrite at the same index, a second index |
| `hq230g_b_abs_table_sub_access` | (b) `p230abs_sub 4`: `table $0-t $1` in the abstraction's top canvas, the accesses in its `pd sub` (poly.pd's shape) | as (a) |
| `hq230g_c_two_subs` | (c) `p230abs_two 4`: `table $0-t $1` on top; `pd on` writes it, `pd off` reads it at its inlet's index and writes the value + 100 back (poly's NoteOn / NoteOff nesting) | a read is followed by a write of 100 more at its index; the next read sees it |
| `hq230g_d_abs_writer` | (d) the top patch declares `table tq 4` and reads it; the abstraction `p230abs_wr tq` writes it (`tabwrite \$1`) | as (a) |
| `hq230g_e_top_write_sub_read` | (e) the top patch declares `tq` and writes it; its `pd sub` reads it | as (a) |
| `hq230g_f_two_instances_sub` | two instances of `p230abs_sub 8` | each reads only its own table |

The eleven rows are in `paramvec-rows.txt` (the `param_vectors` leg's `PARAMVEC_LISTS`) and PASS every column (hvcc native
and emcc vs the golden, pdlang native and wasm vs the golden and hvcc, descriptors, ARM link).

`hq230f_split_refused` (no events, no golden row) is shape (d) without its reader: the top patch declares `table tq 4`
and `p230abs_wr tq` writes it. The queue lowers it (`hvtabq_tests.rs`).

## Still refused (unit tests in `crates/pdlang-control/src/control/hvtabq_tests.rs`)

- A name that still holds a `$` after the load; an `@hv_table`, a zero-length table, a `tabwrite` of an undeclared
  table, a patch with a `tabwrite~` (also inside a sub-patch); a table declared twice (e.g. a plain `table t` inside an
  abstraction used twice), refused by `table_defs`.
- A `poly` box keeps `POLY_HV_REFUSAL`: the spliced body of poly.pd lowers and matches hvcc on test-poly.pd, but the
  box is not gated against hvcc yet.
