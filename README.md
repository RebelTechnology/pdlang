# pdlang

pdlang is a native, LLVM-backed compiler for [Pure Data](https://puredata.info) (`.pd`) patches, written in
Rust. It reads a patch and the abstractions it loads, builds LLVM IR for it and writes an object file (or
assembly, or LLVM IR) for one of three targets from the same IR: native, wasm32 and Cortex-M (the OWL pedal).
The audio path is compiled code with no interpreter; your program links the object and drives it through a
small C interface.

```sh
pdlang -c examples/host-c/tone.pd -o tone.o
pdlang -c --target=wasm32 examples/host-c/tone.pd -o tone-wasm32.o
pdlang -c --target=thumbv7em-none-eabihf examples/host-c/tone.pd -o tone-thumbv7em.o
```

A patch pdlang cannot compile is refused with an error that names the object and the line; it never writes
a wrong output silently. Every claim of parity is measured, never assumed.

## Compatibility modes

Where vanilla Pd and hvcc behave differently, `-fcompat=` names the reference pdlang follows:

| Mode | Output |
|---|---|
| `-fcompat=pdlang` (the default) | `libpd` mode with faster kernels that stay virtually indistinguishable from vanilla Pd, each listed in [docs/DESIGN-compat.md](docs/DESIGN-compat.md) |
| `-fcompat=libpd` | vanilla Pd 0.56-5's kernels and rules, matching the libpd library |
| `-fcompat=hvcc` | hvcc's output, for matching an existing hvcc build |

## Where to start

- [docs/USER-GUIDE.md](docs/USER-GUIDE.md): installing, compiling a patch, writing a host, C externals.
- [docs/CLI.md](docs/CLI.md): every command-line option.
- [docs/OBJECTS.md](docs/OBJECTS.md): which objects work.
- [CONTRIBUTING.md](CONTRIBUTING.md): building and testing in the pinned container, and getting a change accepted.

pdlang builds and is tested inside the container image `ci/Dockerfile` defines (`ci/container.sh`); you need
`docker` and `bash`.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

---

Created by [Martin Klang](https://github.com/pingdynasty). Written by [ten thousand monkeys](https://tenkm.org).
