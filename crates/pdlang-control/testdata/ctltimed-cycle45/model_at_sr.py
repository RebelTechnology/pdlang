#!/usr/bin/env python3
"""Run harness/control_timed_model.py's model at another sample rate (cycle 45 evidence).

    python3 model_at_sr.py SR PATCH.pd [ITERS]

Sets the model module's TEMPLATE_SR (read at call time by its ms<->samples and
`system samplerate` rules) and prints the modelled trace. Read-only use of the spec.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "harness"))
import control_timed_model as m  # noqa: E402

m.TEMPLATE_SR = float(sys.argv[1])
print("\n".join(m.model_trace(Path(sys.argv[2]).resolve(), int(sys.argv[3]) if len(sys.argv) > 3 else 1)))
