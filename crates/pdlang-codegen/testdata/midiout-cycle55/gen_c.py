#!/usr/bin/env python3
"""Regenerate hvcc_gen_C.txt (cycle 55, w1-midiout): hvcc's GENERATED C for three test_midi_out
vectors (the message-function section of Heavy_heavy.cpp: the extern send that calls the send hook,
the pack, the libs/pd chain), plus the diff of test_midi.cpp's and test_midi_out.cpp's `main`.

Run INSIDE the pinned image from the tree root (it uses harness/control_vectors.py's hvcc driver):
  bash ci/container.sh run python3 crates/pdlang-codegen/testdata/midiout-cycle55/gen_c.py > crates/pdlang-codegen/testdata/midiout-cycle55/hvcc_gen_C.txt
"""
import difflib
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

VECTORS = ["test-noteout", "test-ctlout-pack", "test-pgmout"]


def main() -> int:
    scratch = Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "midiout_gen_c"
    print("# hvcc generated C, cycle 55 (w1-midiout) -- gen_c.py, do not edit by hand")
    errs = 0
    for v in VECTORS:
        pd = cv.TESTS / "pd" / "midi_out" / f"{v}.pd"
        hv = cv.run_hvcc(pd, scratch / v)
        st = [(s["stage"], s["has_error"], len(s.get("warnings", []))) for s in hv["stages"]]
        errs += sum(1 for s in hv["stages"] if s["has_error"])
        print(f"\n===== {v}.pd  stages (stage, has_error, n_warnings): {st}")
        src = (scratch / v / "c" / "Heavy_heavy.cpp").read_text().splitlines()
        a = next(i for i, l in enumerate(src) if "Send Function Implementations" in l)
        b = next(i for i, l in enumerate(src) if "Context Process Implementation" in l)
        for i in range(a, b):
            print(f"{i + 1:5d}  {src[i]}")
    t = cv.TESTS / "src"

    def main_of(p: Path):
        s = p.read_text().splitlines()
        k = next(i for i, l in enumerate(s) if l.startswith("int main("))
        return s[k:]

    print("\n===== diff of `main` (tests/src/test_midi.cpp -> tests/src/test_midi_out.cpp)")
    d = list(difflib.unified_diff(main_of(t / "test_midi.cpp"), main_of(t / "test_midi_out.cpp"), lineterm="",
                                  fromfile="test_midi.cpp main", tofile="test_midi_out.cpp main"))
    for l in d:
        print(l)
    print(f"\n# vectors={len(VECTORS)} hvcc_errors={errs} main_diff_lines={sum(1 for l in d if l[:1] in '+-' and l[:3] not in ('+++', '---'))}")
    return 1 if errs else 0


if __name__ == "__main__":
    sys.exit(main())
