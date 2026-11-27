#!/usr/bin/env python3
"""Move the JIT tests' `pdlang_process` calls to the per-channel ctx ABI.

Every test under crates/pdlang-codegen/src that looks up `pdlang_process` with its own planar
`type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);` gets the shared helper
`crate::lower::abi::test_proc::PlanarProc` instead, whose `call(ctx, out, n)` keeps the planar
buffer and passes its two channel pointers. The local `type ProcFn` line goes when nothing else
in the file names `ProcFn`. Files with other process signatures (`pdlang_process_in`) are left
for hand edits. Run from the repository root: python3 crates/pdlang-codegen/planar_proc.py
"""
import pathlib
import re
import sys

ROOT = pathlib.Path("crates/pdlang-codegen/src")
LOOKUP = 'unsafe { ee.get_function::<ProcFn>("pdlang_process") }'
HELPER = "crate::lower::abi::test_proc::PlanarProc::get(&ee)"
TYPE_LINE = re.compile(r'^[ \t]*type ProcFn = unsafe extern "C" fn\(\*mut u8, \*mut f32, i32\);\n', re.M)


def main() -> int:
    changed = 0
    for p in sorted(ROOT.rglob("*.rs")):
        text = p.read_text()
        if LOOKUP not in text or p.name == "test_proc.rs":
            continue
        new = text.replace(LOOKUP, HELPER)
        rest = TYPE_LINE.sub("", new)
        if "ProcFn" not in rest:
            new = rest
        if new != text:
            p.write_text(new)
            changed += 1
            print(p)
    print(f"{changed} files changed", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
