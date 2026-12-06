#!/usr/bin/env python3
"""values.py -- the distinct sample values of each constant-output B92 probe render (pdlang natM, which the sweep
showed bit-identical to hvcc: 0 differing samples), to confirm the PREDICTED.txt constants the probes were built to
discriminate. Usage: python3 values.py <sweep out dir> <row> [<row> ...]"""
import struct
import sys
from pathlib import Path

out = Path(sys.argv[1])
for row in sys.argv[2:]:
    data = (out / "rows" / row / "natM.f32").read_bytes()
    vals = struct.unpack(f"<{len(data) // 4}f", data)
    distinct = sorted(set(vals))
    print(f"{row}: {len(vals)} samples, distinct values {distinct[:8]}{' ...' if len(distinct) > 8 else ''}")
