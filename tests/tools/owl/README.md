# OWL pedal tools

How a pdlang object links into OwlProgram for the OWL pedal (the image builds and emits for ARM; linking, uploading
and recording are device runs outside the gates), and an OWL host shim. Section 1 is the wrapper's contract with a
pdlang object; section 2 drives a pdlang module on x86-64 the way OwlProgram's wrapper drives a patch.

The OWL device test kit (timecoded probes, their build and the recording compare) and the script that builds hvcc's
own OWL sources with the c2owl `Channel-X` default fix are not in this tree: they are measuring tools kept
in a separate tools collection outside this repository, cited by `docs/OWL-PROFILING.md`.

## 1. Linking a pdlang object into OwlProgram

Build the pedal's object with `pdlang -c --target=thumbv7em-none-eabihf -O2 -fcompat=<mode>` (and its header with
`-emit-header`, which includes `pdlang.h`, the ctx ABI every object shares: its types, entry points and hooks, and
`PDLANG_CTX_ABI`), then link it with OwlProgram (`PLATFORM=OWL2`). Use this recipe: the `PdlangPatch.hpp` wrapper
around the persistent-state ABI (`docs/STATE-ABI.md`; the wrapper includes the patch's `.h`, which includes
`pdlang.h` and lists what the object exports; compile with the repo's `include/` on the include path, so a changed
signature is a compile error in the wrapper) and the `fix/ld-data-align` linker script. The wrapper passes the
pedal's parameters A and B to the patch as `Channel-A` / `Channel-B`: it looks up each name's input entry in
`pdlang_param_info` once and calls `pdlang_send` with that index and one float atom (the module exports no
`pdlang_send_message`; `PdlangPatch.cpp` is maintained with OwlProgram, outside this repository).

**Host output (`PDLANG_CTX_ABI` 3).** The wrapper's `pdlang_host_send` hook is
`void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n)`: `send` is
the index of the send's `pdlang_param_info` entry (type 1 or 3 for an `s NAME @owl` / `@hv_param` send, 5 for a MIDI
output send), not the name's hash, and each atom is a `pdlang_atom` of type 1 (read `atoms[i].f`); a bang is
`n == 0`. The descriptor carries no hash: a wrapper looks the indices of its output names up by name once after
`pdlang_init` and switches on the index, as it finds `Channel-A` / `Channel-B`. `PdlangPatch.cpp` must be updated to
this signature and to the struct without the hash; a wrapper written for an earlier ABI stops at the `PDLANG_CTX_ABI`
check or at the compile against `pdlang.h`.

**Block allocation (B6).** The `PdlangPatch.hpp` wrapper must own the state as one allocation per block, not one flat
ctx: read the block table from the object (`pdlang_block_info(0, NULL)` for the count, then one entry per block),
allocate each block `size` bytes at `align` (16) in allocation order -- the hot block (block 0) first, then the
CONTROL blocks, then the SAMPLE blocks smallest-first -- and call `pdlang_init_blocks(blocks, sr, heap, heap_bytes)`
with `blocks[i]` block `i`'s base and `heap` the C externals heap of `heap_bytes = pdlang_heap_size()` bytes, 16-byte
aligned, which it places in SDRAM (NULL and 0 when `pdlang_heap_size()` is 0; `pdlang_heap_stats(ctx, &stats)` after
the init reads it back). `blocks[0]` (the hot block) is the ctx every other call takes. On OWL2 the wrapper allocates the
hot block from the fast region (DTCM) first, so the first-fit heap lands the most-touched state there; a header-only
firmware may use the `PDLANG_NUM_BLOCKS` / `PDLANG_BLOCK_<i>_SIZE` / `PDLANG_HEAP_SIZE` defines to size them at compile
time. A
single-tier wrapper that wants one flat allocation keeps `pdlang_ctx_size()` + `pdlang_init(ctx, sr)` and renders
the same samples bit for bit (the host shim's `-DPDLANG_HOST_ONE_CTX` form, `examples/host-c/main.c`).

## 2. The OWL host shim (`pdlang_owl_shim.c`)

`pdlang_owl_shim.c` drives a pdlang module (ctx ABI, `render-emit-ctx`) on x86-64 the way OwlProgram's patch wrapper
(`Tools/HeavyPatch.tpl.hpp`) drives a patch on the pedal, with `tests/tools/param_hv_main.c`'s command line and event list
(trace, `info`, `audio`): OwlProgram's fallback log / pow tables are installed before the first block; a `send` to a
wrapper parameter sets the parameter's position, and the shim sends `position * (max - min) + min` to it before every
32-frame block (the OWL2 block), whose process call writes straight into the output's two channel buffers
(`out[0]` / `out[1]`, as the pedal passes its AudioBuffer's channels); buttons and every other receiver get the event's message as sent; the trace prints
floats with OwlProgram's two-decimal `msg_ftoa`. The parameter list is `owl_params.h`, which
`tests/tools/param_vectors.py` `owl_params_h` makes from a Heavy IR's receivers as OwlProgram's
`Tools/build_send_receive_constants.py` lists them (each `@owl` receiver and each `Channel-<X>` receiver, with its
range, normalised default and whether it is a button). `tests/tools/test_plib.py` (`OwlParams`, `OwlDrive`) checks both
on a fake module; `docs/DESIGN-memory.md` step B6 builds the OWL host on the shim.

**State: one allocation per block (B6).** Like OwlProgram's wrapper on the pedal, the shim places each ctx block with
its own allocation rather than one flat ctx. It reads the block table (`pdlang_block_info(0, NULL)` for the count,
then one entry per block; block 0 is the hot block, the rest follow by descending `per_sample`, ties smallest-first),
allocates each block `size` bytes at `align` (16) in that order -- hot, then the CONTROL blocks, then the SAMPLE blocks
smallest-first, the first-fit order of a heap with a small fast region -- allocates the C externals heap of
`pdlang_heap_size()` bytes apart (none when it is 0), and calls `pdlang_init_blocks(blocks, sr, heap, heap_bytes)`.
`blocks[0]`, the hot block, is the ctx base every other call (`pdlang_process`,
`pdlang_send`) takes, exactly as `pdlang_init_blocks` leaves it. The audio and trace are bit-identical to the
flat `pdlang_ctx_size()` + `pdlang_init(ctx, sr)` form; build the shim with `-DPDLANG_HOST_ONE_CTX` for that flat
reference (`examples/host-c/main.c`'s `place_blocks` is the same pattern, step B4).
