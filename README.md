# pdlang

pdlang is a native, LLVM-backed compiler for [Pure Data](https://puredata.info) (`.pd`) patches, written in
Rust. It reads a patch and the abstractions it loads, builds LLVM IR for it and writes an object file (or
assembly, or LLVM IR) for one of three targets from the same IR: native, wasm32 and Cortex-M. Other targets
can be cross-compiled from the same IR.

The audio path is compiled code with no interpreter. With `-fhost-gui`, a host can also drive the patch's 
GUI boxes (sliders, toggles, number boxes, message boxes) and read their values back in realtime.

```sh
pdlang -c examples/host-c/tone.pd -o tone.o
pdlang -c --target=wasm32 examples/host-c/tone.pd -o tone-wasm32.o
pdlang -c --target=thumbv7em-none-eabihf examples/host-c/tone.pd -o tone-thumbv7em.o
```

pdlang compiles virtually all of vanilla Pd's objects, and supports C externals. It compiles
`expr` and `expr~` directly into the audio graph.

A patch that pdlang cannot compile is refused with an error that names the object and the line; it never
writes a wrong output silently. Every claim of parity is measured, never assumed.

## Compatibility modes

Where vanilla Pd and hvcc behave differently, `-fcompat=` names the reference pdlang follows:

| Mode | Output |
|---|---|
| `-fcompat=pdlang` (the default) | `libpd` mode with faster kernels that stay virtually indistinguishable from vanilla Pd, each listed in [docs/DESIGN-compat.md](docs/DESIGN-compat.md) |
| `-fcompat=libpd` | vanilla Pd 0.56-5's kernels and rules, matching the libpd library |
| `-fcompat=hvcc` | hvcc 0.17.3's output, for matching an existing hvcc build |

## Where to start

- [docs/USER-GUIDE.md](docs/USER-GUIDE.md): installing, compiling a patch, writing a host, C externals.
- [docs/CLI.md](docs/CLI.md): every command-line option.
- [docs/OBJECTS.md](docs/OBJECTS.md): which objects work.
- [CONTRIBUTING.md](CONTRIBUTING.md): building and testing in the pinned container, and getting a change accepted.

pdlang builds and is tested inside the container image `ci/Dockerfile` defines (`ci/container.sh`); you need
`docker` and `bash`.

## Acknowledgements

- [Pure Data](https://puredata.info) was created by Miller Puckette, and is developed by him and its contributors
  ([pure-data](https://github.com/pure-data/pure-data), Standard Improved BSD licence). pdlang follows Pd 0.56-5, and
  builds some of its C sources into the externals runtime: `m_pd.h`, the `extra/` externals and its FFT, with Takuya
  Ooura's FFT (`externals/PROVENANCE`, `externals/licenses/PD-LICENSE.txt`).
- [hvcc](https://github.com/Wasted-Audio/hvcc), the Heavy compiler, was created by Martin Roth, Joe White and the
  Enzien Audio team, and is maintained by Wasted Audio (GPL-3.0). It is the reference of `-fcompat=hvcc`, and the test
  suite holds its test patches and [heavylib](https://github.com/Wasted-Audio/heavylib)'s abstractions (MIT)
  (`tests/PROVENANCE`).
- [libpd](https://github.com/libpd/libpd) was created by Peter Brinkmann, and is developed by Dan Wilcox and the libpd
  team (Standard Improved BSD licence). It is the reference that the libpd and pdlang modes are measured against.
- [LLVM](https://llvm.org), originally created by Chris Lattner and Vikram Adve (Apache-2.0 with LLVM exceptions),
  generates the code, through [inkwell](https://github.com/TheDan64/inkwell) (Apache-2.0).

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

---

Created by [Martin Klang](https://github.com/pingdynasty). Written by [ten thousand monkeys](https://tenkm.org).
