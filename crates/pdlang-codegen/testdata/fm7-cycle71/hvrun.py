import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, "harness")
import control_vectors as cv  # noqa: E402

pd = Path(sys.argv[1]).resolve()
work = Path(sys.argv[2])
work.mkdir(parents=True, exist_ok=True)
hv = cv.run_hvcc(pd, work / "hv")
print("hvcc errors:", [e for s in hv["stages"] for e in s["errors"]])
c_dir = work / "hv" / "c"
shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
r = subprocess.run([str(work / "heavy_NONE"), "2"], capture_output=True, text=True)
print("hvcc native rc", r.returncode, "stdout", r.stdout.strip()[:200], "stderr", r.stderr.strip()[-300:])
