# pdlang design: the compatibility switch `-fcompat=pd|hvcc` (B105)

Status: cycle 104 (B105 step 1). Operator item B105 (2026-11-05) asks for ONE compiler switch for every place where vanilla Pd
and hvcc behave differently. Planner decision D110 fixed its shape:

* The switch is `-fcompat=pd|hvcc`, on the public driver (`docs/CLI.md`) and on the internal `render-emit-*` commands.
* `hvcc` reproduces hvcc: the output of every release before B105, byte for byte. It is the reference of the hvcc parity gate
  (G1), so every gate row keeps its inf.
* `pd` follows vanilla Pd 0.56-5's own kernels and rules (G6).
* The default stays `hvcc` until B105 steps 1-4 have landed; then the default moves to `pd` (a later operator decision).

The measured differences are in `docs/RESEARCH-pd-vs-hvcc-kernels.md`. The parser's `pdtree::Compat` is a separate, internal
axis (how a `.pd` file is read) and is not part of this switch.

## How the value travels

One value, never per-object flags:

1. The driver (`Project/src/driver/opts.rs`, `parse_compat`) and the render commands (`Project/src/main.rs`, `split_compat`,
   stripped from anywhere in the argv like `--noise-seed=`) parse `-fcompat=<v>` into `pdparse::CompatMode`
   (`Hvcc` default, `Pd`). A bad value is a usage error naming it, as `-fdiagnostics-format=`.
2. It is stored on the patch, `Patch::compat` (like `Patch::random_seeds`), so every lowering entry point sees it without a new
   parameter.
3. The lowering asks it where a rule differs. Today that is one place, `slice0/build.rs`: each `phasor~` slot gets
   `OscInstance::pd = (compat == Pd)`. The per-form code (`eval.rs`, `abi.rs`, `rt.rs`, `queue_gen.rs`) reads that slot flag.

In `hvcc` mode no new IR is emitted anywhere: `harness/evidence/pdcompat-cycle104/irdiff-summary.txt` compares master's and the
branch's IR on all 131 corpus rows with `phasor~` or `osc~` (driver `-S -emit-llvm`, `render-emit-mul`, `render-emit-ctx`):
524 of 524 identical.

## Step 1 (cycle 104): `phasor~`

Pd (`d_osc.c:87-116`) keeps the phase as a double offset by 3*2^19, which is a 32-bit fraction on a 2^-32 grid. Each sample it
outputs the fraction rounded to the nearest float (which can be exactly 1.0f), then adds the float32 product `in * conv`,
`conv = (float)(1./sr)`; the double add rounds that step to the nearest 2^-32 unit. hvcc truncates the step toward zero and
outputs the top 23 bits, truncated.

pd mode keeps hvcc's 4-byte uint32 phase (one IR for every target, no double arithmetic per sample, G2) and changes the two
roundings:

* **Step:** `inc = rint((float)(f * (float)(1/sr)) * 2^32)` mod 2^32 (`kernels.rs` `freq_to_inc_pd`, `pd_conv32`, `pd_step`).
  The scale by 2^32 is exact in f32, so `f * ((float)(1/sr) * 2^32)` is Pd's product times 2^32.
* **Output:** `out = (float)phase * 2^-32`: `uitofp` rounds to nearest, the scale is exact (`phasor_sample_mode`,
  `pd_phase_out`).

Every form takes it: a constant frequency (the init increment), a message-driven frequency on the static schedule
(`rt.rs` `CtlOp::PhasorFreq`) and on the run-time queue (`queue_gen.rs` `QStmt::SetInc` on the cells listed in `pd_cells`), and a
signal-rate frequency inlet (`eval.rs` `Signal::PhasorSig`, the per-sample step, with its own init constant `pdphs_conv32` in the
persistent-state ABI). `osc~`'s inner phasor stays hvcc's in both modes until step 2.

Ties: when `|f * conv| < 2^-9` the scaled product can end in exactly .5. Pd rounds the sum `phase + step` to even, pdlang rounds
the step to even. Both agree while the phase is even, which holds from phase 0 under a constant frequency (an even tie step
keeps it even); unit tests cover four tie frequencies. After a frequency change on an odd phase, pdlang can sit one 2^-32 unit
from Pd (a constant offset, about -190 dB); this is not measured on a patch.

Measured (`harness/evidence/pdcompat-cycle104/RESULTS.md`): pd mode is bit-identical to libpd on all 52 rows of the cycle-103
phasor~ sweep (hvcc mode: 25 rows below 90 dB, down to 8.76 dB); emits and links for thumbv7em-none-eabihf (no `.f64`
instruction) and wasm32.

Not covered by step 1: the phase inlet (inlet 1) keeps hvcc's rule in both modes; on thumbv7em the signal-rate pd form calls
`rintf` per sample (FPv4-SP has no VRINT; not benchmarked).

## Where the later B105 steps plug in

Each later step adds a `CompatMode::Pd` branch at the one place its rule is lowered, reading `Patch::compat` (or a slot flag set
from it in `build.rs`), and leaves `hvcc` mode's IR unchanged (the same irdiff check):

| Step | Behaviour (RESEARCH section) | Where |
|---|---|---|
| 2 | `osc~` / `cos~`: Pd's 2048-point cosine table instead of hvcc's polynomial ("osc~ and cos~") | `kernels.rs` `osc_sample` and the `cos~` lowering in `eval.rs`; `osc~`'s phase also takes Pd's step from step 1 |
| 3 | the 64-sample message tick and `line~`'s block ramp ("line~ and message timing"; design `docs/DESIGN-pd-ticks.md`, cycle 104 w3-ticks) | the control plan and the run-time queue (`control/`, `slice0/abi.rs` message delivery) |
| 4 | `delread~` / `delwrite~` delay rounding ("delread~ / delwrite~") | `slice0/` delay lines |
| - | `noise~`: Pd's own generator and seeding | the `noise~` kernel (`eval.rs`); out of the parity bar, B105 lists it last |
