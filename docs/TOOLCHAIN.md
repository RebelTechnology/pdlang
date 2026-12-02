# pdlang — Toolchain Ground Truth

**Current toolchain (cycle 29 + cycle 30, BACKLOG B6 parts 1+2, Plan D55/D56/D58): a pinned build container.**
Every build, test, parity render and benchmark runs INSIDE the image built from
[`ci/Dockerfile`](../ci/Dockerfile) by [`ci/container.sh`](../ci/container.sh).
The AL2 host's glibc 2.26 is what forced the old LLVM-11-era pins (below); the
container removes that constraint. Every version here was printed by the tool
itself inside the image (`ci/run.sh` prints them at the start of every tier;
evidence `35ea9b65:harness/evidence/toolchain-cycle29.txt`).

## Pins (exact version + checksum/digest)

| Tool | Version | Source + checksum (sha256, verified in the Dockerfile; equal to the digest GitHub / static.rust-lang.org publish) |
|---|---|---|
| base image | Ubuntu 24.04.5 LTS (noble) | `ubuntu:24.04@sha256:24737cef17f4e22b1977df7d9a05e77c4e28b7da5b8911f8d8ccda136bf3573c` |
| **LLVM** (llvm-config, static libs, clang, lld, llvm-objdump/readelf) | **23.1.4** | `LLVM-23.1.4-Linux-X64.tar.xz` (github.com/llvm/llvm-project release) `25d814fda50d5fb0084b42be09605d8b1595d49d5e2e03a3345d7e112ff6f9f3`; prefix `/opt/llvm`, `LLVM_SYS_231_PREFIX=/opt/llvm` |
| **inkwell** | **=0.11.0**, feature **`llvm23-1`** | crates.io (Cargo.lock checksum); pulls `llvm-sys 231.0.1`, `inkwell_internals 0.16.0`. 0.11.0 is the newest published inkwell; `llvm23-1` is its newest LLVM feature. |
| **Rust** (rustc, cargo, rustfmt, clippy) | **1.99.1** (rustfmt 1.10.0, clippy 0.1.99) | `rust-1.99.1-x86_64-unknown-linux-gnu.tar.xz` standalone installer `231fcae47ee950621374725b5fc3b5441d2fbda2955ac45dd7dc816d8876cfe7`; `/opt/rust`. `rust-toolchain.toml` pins the same channel for rustup users. |
| **wasi-sdk** (clang driver, wasm-ld, wasi-libc sysroot) | **34.0** (clang/LLD 23.1.0, wasi-libc `2e6fb9d8ee0c`) | `wasi-sdk-34.0-x86_64-linux.tar.gz` `b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4`; `/opt/wasi-sdk`; link target `--target=wasm32-wasip1` (the old `wasm32-wasi` name is superseded) |
| **wasmtime** CLI | **50.0.0** (ebe5e8df1 2026-10-20) | `wasmtime-v50.0.0-x86_64-linux.tar.xz` `77c19ee0437991f9ac7837b9c269d9c7076744f85dad263fea5214cc2723c7ff`; `/opt/wasmtime/wasmtime` |
| **ARM GNU** (arm-none-eabi-gcc/ld/objdump/readelf, newlib multilibs) | **xPack 15.2.1-1.1** (gcc 15.2.1 20251203, GNU ld 2.45.1) | `xpack-arm-none-eabi-gcc-15.2.1-1.1-linux-x64.tar.gz` `da6a49ad4003944b823c6c93702a8787c922ab34bd7e918ec0eaf6933a9b1ff6`; `/opt/arm-gnu/bin` (`ARM_GNU_BIN`) |
| **emscripten / emcc** (the D54 wasm oracle compiler, cycle 30) | **6.0.13** (`e13ee988ce3d87a738dd8f3661d02223308c412a`; clang 24 / binaryen from the release; == `owlprogram:develop`'s `/opt/emsdk`) | three sha256-checked downloads, unpacked into emsdk's own layout at `/opt/emsdk` (no unchecked `emsdk install`): **emsdk** commit `35659964bc2762fffec0d257997fb61475f765b7` (GitHub archive `e3ef5e4a46753aecc700ec72f81abda6d0601a262c5afe2669323ce2721a22b8`; its `emscripten-releases-tags.json` maps 6.0.13 → `eb132757325583b787fe9414b09afea9442b72ad`, asserted in the build); **release** `wasm-binaries.tar.xz` for `eb13275…` (storage.googleapis.com emscripten-releases-builds) `cda6801012ff3319a539111826ed02a9abd7eff135c2ef261c8941caf5a3763e` — includes emscripten's PREBUILT sysroot cache; its clang-24, emcc.py and cache libc.a are byte-identical to `owlprogram:develop`'s; **node** 24.19.0 `14b342e71204f811bde6153be8e04b62aef63c236fef92b55f9c83154b409647` (== nodejs.org SHASUMS256). `.emscripten` written as `emsdk activate` does; `emscripten-version.txt` set to `"6.0.13"` as `emsdk install` does (the tarball says `6.0.13-git`). The emsdk / release digests are the ones measured on first download (2026-10-28): Google publishes no digest for the release tarball and GitHub archive tarballs are not guaranteed stable — a changed artifact FAILS the build. Env: `EM_CONFIG`, `EMCC`, `EMXX`; cache `/opt/emsdk/upstream/emscripten/cache` made `a+rwX` (emcc takes a lock in it). |
| **libpd** = **vanilla Pure Data** (the Phase 4b reference renderer, cycle 102; `harness/pdref.py`, and `harness/plibpd.py` with `harness/pd_io_driver.c` for the driven OWL library leg, cycle 122) | **libpd 0.16.1** (tag commit `ba0dc63262901d658af8bbda5e619a60fa975e78`, 2026-06-21) with **Pd 0.56-5** (pure-data commit `f009fd8d7b537e209e09898d487fdf1bf547da2b` = tag `0.56-5`, exactly the commit libpd 0.16.1's `pure-data` submodule points at) | two sha256-checked GitHub archives (a commit archive carries no submodule): **libpd** `ba0dc632….tar.gz` `7432b9108d6741f8ca5fd786ce83ed391d92b5197e93fd3762a5e81ae663095d`, **pure-data** `f009fd8d….tar.gz` `29ad07f1f13dd199e2ebcd3c486dca4c496e4874dd856c925dc3891e11e58267` (digests measured on first download, 2026-11-05; GitHub publishes none for archives and does not guarantee them stable, so a changed archive FAILS the build). Built with libpd's Makefile at its defaults (`make STATIC=true libpd`: float32 `t_sample`, Pd's own `-O3 -ffast-math -funroll-loops -fomit-frame-pointer`, `extra/` objects in, single instance), installed to `/opt/libpd` (`lib/libpd.a`, `include/libpd/`); `PDLANG_LIBPD=/opt/libpd`. The build asserts `PD_BUGFIX_VERSION 5` in `m_pd.h`; at run time the driver prints Pd's banner `pd 0.56.5`. |
| gcc / g++ (hvcc oracle renders, native shims, bench) | **13.3.0** (`gcc-13`/`g++-13` = `13.3.0-6ubuntu2~24.04.1`) | Ubuntu apt, exact version pinned (apt verifies against the signed archive index) |
| Python (harness + hvcc venv) | **3.12.3** (`python3.12` `3.12.3-1ubuntu0.17`) | Ubuntu apt, exact version |
| hvcc Python deps (venv `/opt/hvcc-venv`) | Arpeggio 2.0.3, annotated-types 0.8.0, Jinja2 3.1.6, MarkupSafe 3.0.4, pydantic 2.14.1, pydantic_core 2.50.1, pydantic-extra-types 2.11.1, typing_extensions 4.16.0, typing-inspection 0.4.4 | PyPI wheels, `pip --require-hashes` (sha256 per wheel in the Dockerfile) — the SAME versions as the host venv |
| **hvcc** (the oracle) | **v0.17.3** (`../owl-hvcc-migration/upstream/hvcc`) | NOT copied into the image: bind-mounted read-only at its host path and put on the venv path by `hvcc.pth`, exactly as the host venv does. `PDLANG_HVCC_PY=/opt/hvcc-venv/bin/python` tells `harness.py` which interpreter to use. |
| **Python 2.7** (`python2.7`, for OwlProgram's hvcc fork; unused: no harness tool runs the fork, the layer stays until the next image change) | **2.7.18** (with its bundled pip 19.2.3 / setuptools 41.2.0, ensurepip) | `Python-2.7.18.tgz` (python.org) `da3080e3b488f648a3d7a4560ddee895284c3380b11d6de75edb986526b9a814` (its md5 `38c84292658ed4456157195f1c9bcbe1` equals python.org's); built with the image's gcc 13 into `/opt/py27` (no OpenSSL: pip cannot fetch), `/usr/local/bin/python2.7` -> `/opt/py27/bin/python2.7` |
| The fork's Python deps (into `/opt/py27`; unused, as Python 2.7) | Jinja2 2.7.3, MarkupSafe 0.23, enum 0.4.4 (the fork's `requirements.txt` pins Jinja2 and enum; MarkupSafe 0.23 is the release Jinja2 2.7.3 was published against) | PyPI sdists, each sha256-checked in the Dockerfile (the digests PyPI publishes): `Jinja2-2.7.3.tar.gz` `2e24ac5d004db5714976a04ac0e80c6df6e47e98c354cb2c0d82f8879d4f8fdb`, `MarkupSafe-0.23.tar.gz` `a4ec1aff59b95a14b45eb2e23761a0179e98319da5a7eb76b56ea8cdc7b871c3`, `enum-0.4.4.tar.gz` `9bdfacf543baf2350df7613eb37f598a802f346985ca0dc1548be6494140fdff`; installed from the files (`pip --no-index --no-deps`) |
| **the hvcc fork** (unused: OwlProgram's `feature/pdlang` builds with mainline hvcc) | pingdynasty/hvcc `548f94c57617a51a2f4cd6bd1643f7291d61dc40`, OwlProgram master `b995f4c314d1bc59bf7876d00ab621249635894c`'s `Tools/hvcc` | NOT copied into the image; no harness tool reads it (the OwlProgram mount `$PDLANG_OWLPROG_SRC` at `C_OWLPROG` serves the inexact leg's OWL map) |
| other apt (exact versions) | ca-certificates 20260816ubuntu0.24.04.1, curl 8.5.0-2ubuntu10.16, xz-utils 5.6.1+really5.4.5-1ubuntu0.4, zstd / libzstd-dev 1.5.5+dfsg2-2build1.1, libc6-dev 2.39-0ubuntu8.9, binutils 2.42-4ubuntu2.10, make 4.3-4.1build2, libffi-dev 3.4.6-1build1, zlib1g-dev 1:1.3.dfsg-3.1ubuntu2.3, libxml2-dev 2.9.14+dfsg-1.3ubuntu3.10, libncurses-dev 6.4+20240113-1ubuntu2.2, git 1:2.43.0-1ubuntu7.4, file 1:5.45-3build1 | `llvm-config --system-libs --link-static` = `-lrt -ldl -lm -lz libzstd.a -lxml2` |

**Image built (cycle 191, current):** tag `pdlang-ci:c32`, image ID
`sha256:4c75dd08d44ccbcdd905352ad69907686b56d3399ec7f1047ecffbc800ca00a9`
(17.3 GB, built 2026-11-16T22:12Z; 23 min 14 s, because the host's build cache no longer held c31's layers
and every earlier layer was rebuilt from the same pins; the two new layers took 63 s (CPython 2.7.18) and
2 s (the fork's deps)). Same pins as c31 plus the Python 2.7 layers above, which come after every earlier
layer so a warm cache rebuilds only them; label `pdlang.python2=2.7.18`. `ci/container.sh` defaults to it.
The new image ID changes every hvcc reference-store key, so the first runs in c32 are cold hvcc builds.

**Image built (cycle 102):** tag `pdlang-ci:c31`, image ID
`sha256:bb9e14f575ddc374519b673f88ad50d11c03377bfd0e59cb1a6df2b731818d98`
(17.2 GB, built 2026-11-05T18:12Z from a COLD cache, `docker build --no-cache`, ~5.3 min of
build steps; log `35ea9b65:harness/evidence/libpd-cycle102/docker-build-c31.log`). Same pins as c30 plus
the libpd layer above; labels `pdlang.libpd=0.16.1`, `pdlang.pd=0.56-5`.

**Image built (cycle 30):** tag `pdlang-ci:c30`, image ID
`sha256:de3392f0a75e35464726cfa7bfb35fbf4b01feb29cdd86153b0444b7a564cfb1`
(built 2026-10-28 ~10:30Z on top of the cached cycle-29 layers; adds the emsdk
layer, then the unchanged hvcc-venv layer). `ci/container.sh` defaults to it.

**Image built (cycle 29):** tag `pdlang-ci:c29`, image ID
`sha256:6dd9a01fd50898ee5df62a2c0223625ba2a39a6d4e72c8a1cebf7339a378c0fc`
(15.4 GB, built 2026-10-28T09:16Z, 3 min 36 s from a cold cache). The image ID is
NOT bit-reproducible across rebuilds (layer timestamps); reproducibility is
carried by the pins above: every input is a digest/sha256 or an exact apt/PyPI
version, and a changed upstream artifact makes the build FAIL (sha256 mismatch /
version not found) rather than silently drift. Caveat: the apt pins resolve
against the live Ubuntu archive; when Ubuntu supersedes one of those versions the
build fails loudly and the pin must be bumped (snapshot.ubuntu.com was not usable
inside the build without a CA bundle first).

## How to build / enter / run

```
ci/container.sh build            # build + tag pdlang-ci:c32, prints the image ID
ci/container.sh shell            # interactive shell inside the image
ci/container.sh run <cmd> ...    # run one command inside it
ci/run.sh quick|full|bench       # THE gate entry point: re-execs itself inside the image
env -i HOME=$HOME PATH=/usr/bin:/bin SCRATCH_DIR=<dir> PDLANG_HVCC_SRC=<hvcc> PDLANG_REFCACHE_DIR=<store> bash ci/run.sh full   # fresh-shell reproduction
```

`ci/container.sh` bind-mounts the repo / worktree root (rw) and `$SCRATCH_DIR`
(rw; cargo home, cargo target dir, HOME and every build/render), each at its
SAME absolute host path, and the inputs at fixed in-container paths (the `C_*`
values at its top): the hvcc checkout `$PDLANG_HVCC_SRC` (ro), the reference
store `$PDLANG_REFCACHE_DIR` (rw), and, when set, `$PDLANG_FM_SRC`,
`$PDLANG_PLIB_SRC` and `$PDLANG_OWLPROG_SRC` (ro). None has a host default: `PDLANG_HVCC_SRC` is required,
`PDLANG_REFCACHE_DIR` too unless `PDLANG_REFCACHE=off`. It runs as the HOST
uid:gid, so nothing in the tree or scratch becomes root-owned (checked: 0 files
not owned by the host user after a full run). Other settings: `PDLANG_IMAGE`,
`PDLANG_REFCACHE` (see "The hvcc reference store" below); every one is listed in
`ci/README.md` "Inputs".

## The wasm oracle in and out of the container (cycle 30, Plan D54)

`harness/emcc_oracle.py` builds hvcc's generated C with emcc (`-c -O2
-std=c11|c++11 -DHV_SIMD_NONE -Wno-unused-function`, link `em++ -O2
-sSTANDALONE_WASM`) and runs it under wasmtime:

- **in the image** (`PDLANG_CONTAINER=1` and `$EMCC` executable → mode
  `direct`): calls `/opt/emsdk/upstream/emscripten/emcc` directly with the
  image's cache, runs under the image's wasmtime 50. This is what
  `ci/run.sh full`'s wasm leg uses (it governs the exit code; the native-hvcc
  number is printed beside it).
- **on the host** (mode `docker`, the cycle-29 path): every emcc call runs in
  `docker run owlprogram:develop` (cache copied once to scratch), output run
  under `$WASMTIME` / the host wasmtime v13.
- `EMCC_MODE=direct|docker` forces a mode. Both modes produced byte-identical
  hvcc renders on 11 patches (evidence `35ea9b65:harness/evidence/wasm-reproof-cycle30.txt` §2).

## The hvcc reference store (cycle 89 step 1, cycle 90 step 2; BACKLOG B-OP1)

Every gate used to regenerate hvcc's references (hvcc codegen, gcc build + render, emcc build + wasmtime
render) for every row of every run. `harness/refcache.py` keeps what the harness READS from an hvcc build in a
content-addressed store, so a later run with an identical key reuses it. Step 1 (cycle 89) covers the **sweep
route** (`harness.render_n`, `emcc_oracle.render_n_emcc`, `harness.gen_info`: `ci/run.sh sweep`, `sweep-neg`, the
quick sweep of `full`, forms `sig`, the two parity legs) and the **control route**
(`control_vectors.hvcc_ctl_ref`: `cyclone`, forms `ctl`). Step 2 (cycle 90) covers the **param
route** (`param_vectors.hvcc_param_ref` for every probe / fail / audio / audiofail row, `hvcc_desc_ref` for the
descriptor-only rows: `harness/param_vectors.py` runs, forms `par`, and `harness/midi_vectors.py`'s `--audio-probe` /
`--audio-out-probe` rows),
the **midi route** (`midi_vectors.hvcc_midi_ref`: `harness/midi_vectors.py` runs) and the **FascinationMachine report**
(`fm_report.hvcc_probe_ref` for hvcc's verdict + seeds, `hvcc_param_ref` for the parity row: `fm-gate`, `fm`).
Not cached: the hvcc-only `ctlvec` tier, `control_model.py`, `delay_model.py`, `control_timed_model.py`, the
`harness/forms/run_forms*.py` exploration scripts, `midi_vectors.py --verbatim` (it needs hvcc's C dir).
The suite's `refused` rows (`tests/cases/hvrefused.mk`) never run hvcc.

- **Where.** The directory `PDLANG_REFCACHE_DIR` names, outside the tree (required unless `PDLANG_REFCACHE=off`;
  a fresh directory gives a cold store). `ci/container.sh` creates it when missing and mounts it read-write at
  its fixed in-container path (`C_REFCACHE`), and passes the image ID (`PDLANG_IMAGE_ID`). Layout: `entries/<key>/` (artifact files + `manifest.json`),
  `tmp/` (writers' staging).
- **Key** = sha256 of the canonical JSON of: the route and artifact kind; the `.pd` file name and the sha256 of it
  and of every abstraction it can load (`pd_inputs`: whitespace / `;` tokens of each loaded file are looked up as
  `<dir>/<token>.pd` in the patch's directory and in each `#X declare -path`, transitively; hvcc's own `libs/` are
  in the tree hash; an unrelated `.pd` next to it is not in the key); geometry (sr, bs, blocks, or iterations and
  the `--probe-sr` rate); the hvcc seed pin; the build index `i` of `render_n` (an `--n 4` run has four entries);
  `cc` / `emcc` and the build policy on the control route; the container image ID; the sha256 of the hvcc checkout
  the venv python imports (everything but `.git`, `__pycache__`, `*.pyc`) and its commit; the sha256 of
  `harness/refcache.py`; and the code that generates, builds or runs hvcc for that route: `harness.py` +
  `render_driver.c` (native), plus `emcc_oracle.py` and the emcc / wasmtime paths (emcc), or the source text of
  `run_hvcc`, `judge_notifs`, `build_heavy`, `hvcc_emcc_trace`, `_run`, `_lines`, `_no_core`, `hvcc_ctl_ref`,
  `TestCall`, the hvcc driver script, the flag lists and the template main (control), or the B31 dead-fma
  pass and its patterns (`gen-info`). The absolute location of the patch is not in the key.
  Step 2 adds, per route (`refcache.code_key`): the sha256 of the resolved **event bytes** (the `in` lines of an
  `adc~` row included), `cc`, `emcc`, and for the param route whether audio and pdlang seeds were asked for and the
  `<stem>.hvseed.txt` pin value; the sha256 of the driver (`param_hv_main.c`, `midi_hv_main.c`,
  `midi_out_hv_main.c`; keyed by file name + bytes); the source text of EVERY function on the hvcc side (param:
  `run_hvcc`, `judge_notifs`, `TestCall`, `_lines`, `_no_core`, `mv.run`, `mv.lines`, `mv.hvcc_native`,
  `run_hvcc_pinned`, `hvcc_build`, `write_meta`, `c_lit`, `hvcc_emcc`, `hvcc_seeds` + `seed_boxes_deep`,
  `structural_seed_order`, `pd_records`, `_f32_nums`, `f32`, `blocks_of`, `decode_audio`, `audio_raw`, `pin_of`,
  `_param_fresh`, `hvcc_param_ref`; midi: the same helpers with `hvcc_c`, `hvcc_emcc`, `_midi_fresh`,
  `hvcc_midi_ref`; fm: `hvcc_result`, `_probe_fresh`, `hvcc_probe_ref` + the seed functions); and the constants
  (hvcc driver script, SIMD / common / C / C++ flags, emcc / em++ / wasmtime / hvcc python paths). Editing any of
  these, a docstring included, rebuilds that route's entries (over-keying costs a rebuild, never a wrong hit).
- **Stored** (values, not hvcc's C: hvcc names every object with a fresh random id at each build, so its C text
  differs between two builds of one patch, measured cycle 89): native / emcc render = `out.f32` bytes +
  `seeds.json` (+ `status.txt` for emcc); `gen-info` = seeds, `__hv_fma_f` count, the B31 analysis;
  `ctl-ref` = hvcc's notifications dict, the native `HV_SIMD_NONE` trace lines, the emcc trace lines.
  Step 2: `param-ref` = `ref.json` (native `run` and `info` lines, emcc `run` and `info` lines, the pdlang seed
  options `hvcc_seeds` derives from hvcc's C) + `audio_n.f32` / `audio_e.f32` (the raw `audio`-mode bytes of the
  native exe and the emcc wasm, validated by `decode_audio` before they are stored; audio rows only);
  `param-desc` = the `info` lines; `midi-ref` = the native and emcc `run` lines; `fm-probe` = hvcc's verdict
  string + the seed options. Only a build that COMPILES is stored for `fm-probe`. Failures (hvcc / gcc / emcc /
  wasmtime errors, a seed-mapping error: its text names random object ids) are never stored; a build whose C has
  a `cRandom_init` and no pinned seed is a random draw and is never stored (`bypass`). In the param route a
  `<stem>.hvseed.txt` pin makes the draw a function of the key, so those rows ARE stored. The midi route and
  FascinationMachine have no pin: a patch with `random` / `noise~` is rebuilt every run. Measured: of the fm
  gate's five patches only FascinationMachine I is stored; II, III, IV and V bake a `cRandom_init` (8 bypass per
  run), so the fm gate stays ~145 s on a warm run (its hvcc side is ~48 s of it, `fm-hvcc-time.txt`). The
  compliance suite's hvcc goldens (`tests/oracle/hvcc_gen.py`) do not use the store.
  **Never cached: a build index of 1 or more** (`inputs["build"] >= 1`, every route, every mode): a stored build
  is ONE sample; `render_n` build 1, 2, ... of a stability run are always fresh, never read, never written
  (`bypass`). This also makes `harness.py --n K` and `emcc_oracle.py --n K` safe without editing them: build 0
  comes from the store, builds 1 .. K-1 are fresh.
- **Modes** (`PDLANG_REFCACHE`, internal, no public flag): `on` (default) reads, and writes misses; `off` never
  touches the store (today's behaviour exactly); `verify` rebuilds every reference and requires it to equal
  the stored entry byte for byte: a difference raises `RefCacheMismatch` (`REFCACHE VERIFY MISMATCH key=<sha>
  kind=<k> pd=<name>: <artifact>: stored N B vs fresh M B, first differing byte K`), the row / run FAILS, the entry
  is never overwritten; a key with no entry is built and written like `on`. A missing / unwritable store dir, or
  no image ID (not run through `ci/container.sh`), behaves as `off` with one warning line per process. A
  damaged entry (size / sha256 / manifest mismatch) is reported (`CORRUPT entry <key>`), discarded and rebuilt
  in `on`, a failure in `verify`.
- **Summary line.** `ci/run.sh` prints one line when it ends (also on failure):
  `refcache: mode=on dir=... hits=H misses=M writes=W verified=V verify_mismatches=X corrupt=C bypass=B`
  (`python3 harness/refcache.py summary <stats file> --by-kind` adds the per-kind split; the stats file is
  `$SCRATCH_DIR/refcache-stats.<pid>`, one line per event, appended by every harness process).
- **The Curator's cold check.** After any hvcc, toolchain, image, harness or shim change, and every few cycles:
  `PDLANG_REFCACHE=verify bash ci/run.sh full` (or `sweep`, `cyclone`, `forms-gate`). Every cached
  reference is rebuilt from scratch and compared with the store; exit non-zero names the key of any difference.
  Then the store is wrong: remove the named `entries/<key>` (or the whole store) and find out why before trusting
  any cached run. A store that has never been verified after a toolchain change is not evidence.
- **What a hit is NOT.** The stored references are one sample of each build. A stability run (the build-to-build
  spread of hvcc itself) needs fresh builds: `sweep.py` with `--n` or `--emcc-n` above 1 switches the store off
  by itself (it prints `hvcc reference store OFF`; `PDLANG_REFCACHE=verify` stays on). Since cycle 90 the direct
  `harness.py --n K` and `emcc_oracle.py --n K` self-checks are safe too: build index 1 .. K-1 is never read or
  stored (`bypass`); only build 0 comes from the store, so a stability measurement of hvcc itself still wants
  `PDLANG_REFCACHE=off` (build 0 is a stored sample). `verify` is the stronger determinism test: it rebuilds
  everything and compares byte for byte. The param / midi / fm routes cache ONE build per key too; their
  unpinned `random` patches are the exception that is never stored.
- **Housekeeping and the retention rule (PROPOSED in cycle 90; nothing runs automatically, the Curator runs it).**
  Any change to a file in a key leaves that route's old entries unused, and a change to `refcache.py`, the image
  or the hvcc checkout (the "base" every key starts with) leaves ALL of them unused: they are never read again and
  never removed. A hit touches its `manifest.json`, so last use is the manifest's mtime. Tools (all read-only
  with `--dry-run`, which touches nothing, not even a last-used time):
  `python3 harness/refcache.py info` (entries, bytes), `... bases` (entries grouped by the base their keys were
  made with, the current base marked `CURRENT`; needs `PDLANG_IMAGE_ID`, `bash ci/container.sh image-id`),
  `... gc [--dry-run] [--orphans] [--older-than-days N] [--max-bytes B]` (killed writers' staging dirs older than
  a day are always listed; reasons: `orphan` = base differs from the current one or manifest unreadable, `old` =
  not used for N days, `size` = least recently used first until the store fits in B bytes; `--orphans` refuses
  to run without an image ID). Rule:
  1. After a cycle that changed `refcache.py`, the image, the hvcc checkout or a toolchain pin: once the first
     `full` on the new master has refilled the store, `gc --dry-run --orphans`, read it, then `gc --orphans`.
     Safe by construction: no run with the current toolchain and code can hit an orphan.
  2. Every ~10 cycles, or when `info` shows more than 3 GB: `gc --dry-run --older-than-days 14`, then without
     `--dry-run`. This drops the entries of per-route key changes (a `harness.py` or driver edit leaves the base
     alone). A live entry survives: every `full` (Curator and Workers) hits it.
  3. Backstop: `gc --max-bytes 4000000000` (4 GB) after rule 2.
  Measured (cycle 90, private store after one cold `full`, `35ea9b65:harness/evidence/refcache2-cycle90/`): 5988 entries,
  866 MB: `native-render` 1115 / 415 MB and `emcc-render` 1115 / 416 MB (~0.37 MB each: 100 blocks x 480 x 2 ch x
  4 B), `ctl-ref` 2047 / 9 MB, `gen-info` 1071 / 1.3 MB, and the step-2 kinds `param-ref` 202 / 23 MB (an audio
  row carries two f32 files: 0.77 MB each for hvcc's speed patches, 1.6 MB each for FascinationMachine I, the
  largest entry at 3.3 MB), `midi-ref` 435 / 1 MB,
  `param-desc` 2, `fm-probe` 1: step 2 adds 24 MB, 3 %. Each new forms row adds two render entries (~0.75 MB).
  The shared store before this change: 5577 entries, 901 MB, all of one base; `gc --dry-run --orphans` run
  from the cycle-90 tip lists all 5577 (the merge of this change re-bases the store: the first `full` after it is
  COLD for every route; `gc-dry-run.txt` in the evidence dir).
- **Tests.** `python3 harness/test_refcache.py` (in `ci/run.sh quick`; 74 tests, 2.7 s): key inputs of every
  route (event bytes, pin, cc, emcc, audio, seeds, driver file, every function of the path, flags), atomic write
  (crash, killed writer, concurrent writers), verify, damaged entries, build index >= 1, gc plan / dry run /
  orphans / size cap, off == miss == hit == verify for each wired function (step 1: render, emcc render,
  `gen_info`, `hvcc_ctl_ref`; step 2: `hvcc_param_ref`, `hvcc_desc_ref`, `hvcc_midi_ref`, `hvcc_probe_ref`, the
  fm parity row), random draws and failures never stored, the hvcc-side command order of the param and midi
  routes, `run_row` of the midi route uses the store except under `--verbatim`.

## What the host still needs

Only `docker` (25.0.18 here; BuildKit/buildx 0.12.2) and `bash`, plus network
access to github.com, static.rust-lang.org, the Ubuntu archive, PyPI (image
build) and crates.io (first cargo build; cached under scratch afterwards). The
hvcc checkout must exist at `../owl-hvcc-migration/upstream/hvcc`. The host's
LLVM 11 / wasi-sdk-12 / ARM GNU 10.3 / wasmtime 13 installs are no longer used by
the gate (they remain on disk; `harness/wasm_candidate.sh` still falls back to
the host wasmtime v13 when run outside the container, for the host-mode emcc
oracle). The host-mode oracle additionally needs the local `owlprogram:develop`
image; the in-container mode does not.

## Target notes under LLVM 23

- **native x86-64:** `emit_native_object` still targets the HOST cpu name +
  features (`TargetMachine::get_host_cpu_name/_features`), so the native `.o` is
  machine-specific; CI compares it to the committed ref but does not gate on it
  (it is IDENTICAL on this host after the re-baseline — BACKLOG B4).
- **wasm32:** pdlang still emits `wasm32-unknown-unknown` objects itself; LLVM 23's
  generic wasm CPU enables bulk-memory(-opt), multivalue, mutable-globals,
  nontrapping-fptoint, reference-types, sign-ext, call-indirect-overlong by
  default (recorded as `!llvm.module.flags`). wasmtime 50 runs them.
  **fma (cycle 30, B5):** the cycle-27 correctly-rounded IR helper
  (`src/wasmfma.rs`, R20) is DELETED: wasm32 `llvm.fma.f32` lowers to a call
  to wasi-libc `fmaf` again, and wasi-sdk 34's `fmaf` measured 0 mismatches vs
  glibc 2.39 on 6,500,002 triples (wasi-sdk 12: 18,036 on the same sets;
  `35ea9b65:harness/evidence/fmaf-wasi34-cycle30/`).
- **thumbv7em:** `TargetMachine::normalize_triple("thumbv7em-none-eabihf")` now
  returns `thumbv7em-unknown-none-eabihf` (LLVM 11: `thumbv7em-none-unknown-eabihf`);
  the AAPCS-VFP hard-float attributes are unchanged (`Tag_ABI_VFP_args: VFP
  registers`, `Tag_FP_arch: VFPv4-D16`, `Tag_ABI_HardFP_use: SP only`). Link:
  `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs <shim.c> <obj> -lm`.
  **The OWL CPUs (`-mcpu=`, `pdlang_codegen::ARM_CPUS`):** OWL2 (STM32F4, Cortex-M4F) is the default, `cortex-m4`
  with `+vfp4d16sp` (FPv4-SP-D16): no `-mcpu` gives that object, byte for byte. OWL3 (the Genius, STM32H7, Cortex-M7)
  is `-mcpu=cortex-m7`, `+fp-armv8d16` (FPv5-D16, double precision; the object's `Tag_FP_arch: FPv5/FP-D16 for
  ARMv8`, still `Tag_ABI_VFP_args: VFP registers`), the flags OwlProgram's `compile.mk` gives `PLATFORM=OWL3`
  (`-mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-d16`); its link, which `ci/run.sh` full runs on test-osc.pd:
  `arm-none-eabi-gcc -mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=fpv5-d16 --specs=nosys.specs <shim.c> <obj> -lm`
  (newlib's `thumb/v7e-m+dp/hard` multilib). `llvm-objdump -d` decodes an M7 object's FPv5 instructions only with
  `--triple=thumbv7em-none-eabihf --mcpu=cortex-m7` (without it they print as `<unknown>`).
  Still NO run path (no `qemu-system-arm`; D16) — the image does not add one.
- **C externals on wasm32 (`externals/build.sh wasm32`; measured with wasi-sdk 34 and wasmtime 50):**
  the shim leaves a call whose allocation was refused with `longjmp` (`externals/shim/pdshim.c` `alloc_fail`), which wasm
  needs exception handling for: with none of the flags below wasi-sdk's `setjmp.h` is an `#error` ("Setjmp/longjmp
  support requires Exception handling support"). The library is compiled with
  `--target=wasm32-wasip1 --sysroot=$WASI_SDK/share/wasi-sysroot -mllvm -wasm-enable-sjlj -mexception-handling -mllvm -wasm-use-legacy-eh=false`.
  Without the last flag clang emits the legacy `try` form and wasmtime 50 refuses the module
  (`legacy_exceptions feature required for try instruction`); with it the module runs under `wasmtime run` with no engine
  option. wasi-sdk 34's sysroot carries the setjmp support (`lib/wasm32-wasip1/libsetjmp.a`), so no source change in the shim
  was needed; the host's link line adds `-lsetjmp` (without it `__wasm_setjmp` / `__wasm_longjmp` are undefined) and
  none of the exception flags, which matter only where the C is compiled. A host that compiles its own C with these flags
  needs the same engine. The classes' source is plain C99; `phasewrap~` needs `-DSHARED_HIOFFSET=1 -DSHARED_LOWOFFSET=0`
  (cyclone's `shared.h` names the byte order of a `double` for Linux, the BSDs and Windows only), which `build.sh` passes for
  wasm32 and arm. A ctx with externals runs blocks of a multiple of 64 frames: `harness/pdlang_ctx_shim_wasm.c` is built with
  `-DBS=512 -DNBLK=94 -DPDLANG_PRINT_HOOK` for them, as its default 480 is not one.

---

## Superseded (LLVM 11 era, cycles 1–28) — kept for history

Old pins → new: system LLVM **11.1.0** (`/usr`, amzn2-core) → **23.1.4**;
`inkwell 0.4` `llvm11-0` / `llvm-sys 110.0.4` / `LLVM_SYS_110_PREFIX=/usr` →
`inkwell 0.11.0` `llvm23-1` / `llvm-sys 231.0.1` / `LLVM_SYS_231_PREFIX=/opt/llvm`;
wasi-sdk **12** (LLD 11) → **34.0** (LLD 23.1.0); wasmtime **13.0.0** → **50.0.0**;
ARM GNU xPack **10.3.1-2.3** → **15.2.1-1.1**; host gcc **7.3.1** → container gcc
**13.3.0**; hvcc venv Python 3.12.14 (host) → 3.12.3 (container, same hvcc deps);
Rust 1.99.1 (unchanged; now also rustfmt + clippy, which the gate runs as hard
steps). Why the old pins existed: the AL2 host's glibc 2.26 (wasi-sdk 16/20 and ARM
GNU 11.3's `ld` need GLIBC_2.27; yum only offered LLVM 11). The full LLVM-11-era
record (install commands, glibc analysis, the ARM run blocker) is in git:
`git show 8b9969b:docs/TOOLCHAIN.md`. The ARM RUN blocker (no `qemu-system-arm`,
D16) still stands.
