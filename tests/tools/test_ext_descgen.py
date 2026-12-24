#!/usr/bin/env python3
"""Host test of the externals runtime and the descriptor generator. Run inside the CI image:

    ci/container.sh run python3 tests/tools/test_ext_descgen.py

Each of the core's classes (Pd's extra/ externals: `choice`, `lrshift~`, `bob~`) and the synthetic classes written here
or kept in tests/fixtures/externals-desc run through externals/extrt/extrt.c under tests/tools/ext_descgen_driver.c on an
input, and their output is compared with a value the class's own source defines; the generator regenerates the committed
descriptors, checks them against real libpd, describes a library manifest, and refuses the synthetic inputs; every
vendored file's sha256 is its externals/PROVENANCE line's. The classes of another externals library (cyclone's) are that
library's tests. One PASS / FAIL line per case; exit 1 when any case fails.

Every `test_*` function defined here runs, in a process and an empty scratch folder of its own (so none may read what
another writes), PDLANG_DESCGEN_JOBS of them at a time (default 4, fewer on fewer CPUs). A function's lines are printed
together and the functions in the order of this file; one that raises, exits, is killed or makes no check is a FAIL line
with its name."""
import math
import os
import re
import shutil
import signal
import subprocess
import sys
import time
import traceback
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import ext_descgen as g  # noqa: E402

TD = os.path.join(ROOT, "tests", "fixtures", "externals-desc")
checks = 0
fails = 0


def check(name, ok, detail=""):
    global checks, fails
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, "" if ok else " -- " + str(detail)))
    checks += 1
    fails += 0 if ok else 1


def work_dir():
    d = os.path.join(g.scratch(), "test")
    os.makedirs(d, exist_ok=True)
    return d


_extrt = []


def extrt_obj():
    if not _extrt:
        _extrt.append(g.build_extrt(work_dir()))
    return _extrt[0]


def driver(tag, setup, src, flags=()):
    """Build the driver for one class at the given optimisation flags; returns the executable."""
    w = work_dir()
    ext = os.path.join(w, "t_%s.o" % tag)
    r = g.sh([g.cc(), "-w", "-I" + g.INCLUDE] + list(flags) + ["-c", src, "-o", ext])
    assert r.returncode == 0, r.stdout
    drv = os.path.join(w, "t_drv_%s.o" % tag)
    r = g.sh([g.cc(), "-std=c99", "-O1", "-I" + g.INCLUDE, "-DEXTRT_DESCRIBE", "-DDRV_SETUPS=X(%s)" % setup, "-c", g.DRIVER, "-o", drv])
    assert r.returncode == 0, r.stdout
    exe = os.path.join(w, "t_exe_%s" % tag)
    r = g.sh([g.cc(), drv, ext, extrt_obj(), "-lm", "-o", exe])
    assert r.returncode == 0, r.stdout
    return exe


def run(exe, script):
    return g.run_script(exe, script)


def src(rel):
    return os.path.join(g.EXT, rel)


def floats(row):
    return [float(x) for x in row[3:]] if row[0] == "out" else [float(x) for x in row[5:]]


def test_choice():
    exe = driver("choice", "choice_setup", src("src/pd/choice.c"))
    vec = lambda k: " ".join("1" if i == k else "0" for i in range(10))
    rows = run(exe, ["setup", "new choice 0", "msg 0 0 add " + vec(0), "msg 0 0 add " + vec(1), "msg 0 0 list " + vec(1),
                     "msg 0 0 list " + vec(0), "msg 0 0 print"])
    emits = [float(r[5]) for r in rows if r[0] == "emit"]
    prints = [r for r in rows if r[0] == "post" and " age " in r[-1]]
    check("choice add and list select the stored template", emits == [1.0, 0.0], emits)
    check("choice print posts one line per template", len(prints) == 2, prints)
    # an arena that holds one template: the second add is refused, one post, no crash, state intact
    rows = run(exe, ["reset 48000 64 64", "setup", "new choice 0", "msg 0 0 add " + vec(0), "msg 0 0 add " + vec(1),
                     "msg 0 0 add " + vec(2), "msg 0 0 list " + vec(0)])
    msgs = [r[1] for r in rows if r[0] == "msg"]
    full = [r for r in rows if r[0] == "post" and "heap full" in r[-1]]
    emits = [float(r[5]) for r in rows if r[0] == "emit"]
    check("choice add beyond the heap is refused with one post and no crash", msgs == ["ok", "failed", "failed", "ok"] and len(full) == 1, (msgs, full))
    check("choice keeps its state after a refused add", emits == [0.0], emits)
    rows = run(exe, ["reset 48000 64 32", "setup", "new choice 0", "msg 0 0 add " + vec(0), "msg 0 0 list " + vec(0)])
    full = [r for r in rows if r[0] == "post" and "heap full" in r[-1]]
    emits = [float(r[5]) for r in rows if r[0] == "emit"]
    check("choice add larger than the whole heap is refused, no crash", len(full) == 1 and emits == [-1.0], (full, emits))


def lrshift_ref(inp, shift):
    n = len(inp)
    s = max(-n, min(n, shift))
    out = [0.0] * n
    if s >= 0:
        out[: n - s] = inp[s:]
    else:
        out[-s:] = inp[: n + s]
    return out


def test_lrshift():
    exe = driver("lrshift", "lrshift_tilde_setup", src("src/pd/lrshift~.c"))
    inp = [float(i + 1) for i in range(64)]
    for shift in (0, 1, 16, 63, 64, 100, -5, -64):
        rows = run(exe, ["setup", "new lrshift~ %d" % shift, "in 0 0 ramp 1 1", "dsp 0", "tick 0 1"])
        out = [floats(r) for r in rows if r[0] == "out"]
        check("lrshift~ %d equals the reference shift" % shift, len(out) == 1 and out[0] == lrshift_ref(inp, shift),
              (out[0][:6] if out else rows[:3]))


def ser(a, b):
    sig = sum(x * x for x in a)
    err = sum((x - y) ** 2 for x, y in zip(a, b))
    return float("inf") if err == 0 else 10 * math.log10(sig / err)


def test_bob():
    outs = {}
    for tag, flags in (("O2", ["-O2"]), ("fast", ["-O2", "-ffast-math"])):
        exe = driver("bob_" + tag, "bob_tilde_setup", src("src/pd/bob~.c"), flags)
        script = ["setup", "new bob~", "in 0 0 gen 0.3 0.05 0 12345 0.05", "in 0 1 gen 500 0.001 1000 0 0", "in 0 2 const 2",
                  "dsp 0", "tick 0 400 all"]
        rows = run(exe, script)
        outs[tag] = [v for r in rows if r[0] == "out" for v in floats(r)]
    a, b = outs["O2"], outs["fast"]
    rms = math.sqrt(sum(x * x for x in a) / max(1, len(a)))
    check("bob~ 25600 samples through the runtime are non-trivial", len(a) == 25600 and rms > 1e-3, (len(a), rms))
    s = ser(a, b)
    check("bob~ -O2 vs -O2 -ffast-math: SER %s dB" % ("inf" if s == float("inf") else "%.1f" % s), s >= 120, s)


def block(rows, k=0):
    """The last block's samples of output k of instance 0."""
    out = [floats(r) for r in rows if r[0] == "out" and r[2] == str(k)]
    return out[-1] if out else []


def synin_source():
    """A synthetic class whose constructor sends every kind of message to its own inlets: a signal inlet (the idiom of a
    class whose creation argument seeds a signal inlet), a float inlet and a list inlet made with inlet_new, and to
    itself."""
    return r'''
#include "m_pd.h"
static t_class *synin_class;
typedef struct _synin { t_object x_obj; t_inlet *x_sig, *x_ctl, *x_lst; t_float x_main, x_ctlsum; int x_nlist; } t_synin;
static void synin_float(t_synin *x, t_floatarg f) { x->x_main += f; }
static void synin_ft1(t_synin *x, t_floatarg f) { x->x_ctlsum += f; }
static void synin_lst1(t_synin *x, t_symbol *s, int argc, t_atom *argv) { (void)s; (void)argv; x->x_nlist += argc; }
static void synin_bang(t_synin *x)
{
    outlet_float(x->x_obj.ob_outlet, x->x_main);
    outlet_float(x->x_obj.ob_outlet, x->x_ctlsum);
    outlet_float(x->x_obj.ob_outlet, (t_float)x->x_nlist);
}
static void *synin_new(void)
{
    t_synin *x = (t_synin *)pd_new(synin_class);
    t_atom a[3];
    SETFLOAT(a, 1);
    SETFLOAT(a + 1, 2);
    SETFLOAT(a + 2, 3);
    outlet_new(&x->x_obj, &s_float);
    x->x_sig = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    pd_float((t_pd *)x->x_sig, 1);
    pd_bang((t_pd *)x->x_sig);
    pd_symbol((t_pd *)x->x_sig, gensym("a"));
    pd_list((t_pd *)x->x_sig, &s_list, 3, a);
    x->x_ctl = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_float, gensym("ft1"));
    pd_float((t_pd *)x->x_ctl, 2.5);
    pd_float((t_pd *)x->x_ctl, 4);
    x->x_lst = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_list, gensym("lst1"));
    pd_list((t_pd *)x->x_lst, &s_list, 3, a);
    pd_float((t_pd *)x, 7);
    return x;
}
void synin_setup(void)
{
    synin_class = class_new(gensym("synin"), (t_newmethod)synin_new, 0, sizeof(t_synin), 0, 0);
    class_addbang(synin_class, synin_bang);
    class_addfloat(synin_class, synin_float);
    class_addmethod(synin_class, (t_method)synin_ft1, gensym("ft1"), A_FLOAT, 0);
    class_addmethod(synin_class, (t_method)synin_lst1, gensym("lst1"), A_GIMME, 0);
}
'''


def test_inlet_calls(runtime=None):
    """`pd_float`, `pd_bang`, `pd_symbol` and `pd_list` on an inlet are that inlet receiving the message: a signal inlet drops
    it, a float or list inlet forwards it to its method, and an object gets its own method. `runtime` is another extrt.c, for the
    check that the test fails on the one before the inlet case."""
    w = work_dir()
    path = os.path.join(w, "synin.c")
    with open(path, "w") as f:
        f.write(synin_source())
    ext = os.path.join(w, "t_synin.o")
    r = g.sh([g.cc(), "-w", "-I" + g.INCLUDE, "-c", path, "-o", ext])
    assert r.returncode == 0, r.stdout
    drv = os.path.join(w, "t_drv_synin.o")
    r = g.sh([g.cc(), "-std=c99", "-O1", "-I" + g.INCLUDE, "-DEXTRT_DESCRIBE", "-DDRV_SETUPS=X(synin_setup)", "-c", g.DRIVER, "-o", drv])
    assert r.returncode == 0, r.stdout
    obj = extrt_obj()
    if runtime:
        obj = os.path.join(w, "t_extrt_other.o")
        r = g.sh([g.cc(), "-std=c99", "-O1", "-DEXTRT_DESCRIBE", "-I" + g.INCLUDE, "-c", runtime, "-o", obj])
        assert r.returncode == 0, r.stdout
    exe = os.path.join(w, "t_exe_synin")
    r = g.sh([g.cc(), drv, ext, obj, "-lm", "-o", exe])
    assert r.returncode == 0, r.stdout
    try:
        rows = run(exe, ["setup", "new synin", "msg 0 0 bang"])
    except g.Refused as e:
        check("an inlet receives pd_float, pd_bang, pd_symbol and pd_list from its own object's constructor", False, e)
        return
    emits = [float(r[5]) for r in rows if r[0] == "emit"]
    posts = [r for r in rows if r[0] == "post"]
    check("an inlet receives pd_float, pd_bang, pd_symbol and pd_list from its own object's constructor, no crash and no post",
          any(r[0] == "new" and r[1].startswith("inst=") for r in rows) and not posts, rows)
    check("a float and a list sent to an inlet reach its method, an object's own float method runs, a signal inlet drops them",
          emits == [7.0, 6.5, 3.0], emits)


# A synthetic class with two signal inlets after its main one whose constructor runs `body` (the creation argument(s) arrive as `f`
# for A_DEFFLOAT, as `argc` / `argv` for A_GIMME); its perform writes the larger of the main input and inlet 1's.
SCALAR_CLASS = r'''
#include "m_pd.h"
static t_class *%(n)s_class;
typedef struct _%(n)s { t_object x_obj; t_inlet *x_a, *x_b; } t_%(n)s;
static t_int *%(n)s_perform(t_int *w)
{
    int n = (int)w[1];
    t_float *in = (t_float *)w[2], *in1 = (t_float *)w[3], *out = (t_float *)w[4];
    while (n--) { t_float a = *in++, b = *in1++; *out++ = a > b ? a : b; }
    return w + 5;
}
static void %(n)s_dsp(t_%(n)s *x, t_signal **sp)
{
    dsp_add(%(n)s_perform, 4, sp[0]->s_n, sp[0]->s_vec, sp[1]->s_vec, sp[3]->s_vec);
}
static void *%(n)s_new(%(params)s)
{
    t_%(n)s *x = (t_%(n)s *)pd_new(%(n)s_class);
    x->x_a = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    x->x_b = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    outlet_new(&x->x_obj, &s_signal);
    %(body)s
    return x;
}
void %(n)s_setup(void)
{
    %(n)s_class = class_new(gensym("%(n)s"), (t_newmethod)%(n)s_new, 0, sizeof(t_%(n)s), 0, %(types)s);
    class_addmethod(%(n)s_class, nullfn, gensym("signal"), 0);
    class_addmethod(%(n)s_class, (t_method)%(n)s_dsp, gensym("dsp"), A_CANT, 0);
}
'''
DEF = ("t_floatarg f", "A_DEFFLOAT, 0")
GIMME = ("t_symbol *s, int argc, t_atom *argv", "A_GIMME, 0")
SYMDEF = ("t_symbol *s, t_floatarg f, t_floatarg g", "A_DEFSYM, A_DEFFLOAT, A_DEFFLOAT, 0")
A, B = "(t_pd *)x->x_a", "(t_pd *)x->x_b"


def scalar_source(name, ctor, body):
    path = os.path.join(work_dir(), name + ".c")
    with open(path, "w") as f:
        f.write(SCALAR_CLASS % dict(n=name, params=ctor[0], types=ctor[1], body=body))
    return path


def scalar_class(name, ctor, body):
    """Describe a synthetic class through the generator's bring-your-own path; -> (exit code, its output)."""
    path = scalar_source(name, ctor, body)
    r = gen_text(name, ["--class", name, "--setup", name + "_setup", "--src", path])
    return r.returncode, r.stdout


def scalars_line(out):
    lines = [ln for ln in out.splitlines() if ln.startswith("inlet_scalars")]
    return lines[0].split(None, 1)[1] if lines else None


def test_inlet_scalars():
    """The runtime keeps the float `pd_float` gives a signal inlet, and the generator derives which creation argument each is."""
    cases = [
        ("an argument that goes to inlet 1", "synsc_a", DEF, "pd_float(%s, f);" % A, "1=arg0:0"),
        ("an argument per inlet, in the other order, with defaults", "synsc_b", GIMME,
         "pd_float(%s, argc > 1 ? atom_getfloat(argv + 1) : 7); pd_float(%s, argc > 0 ? atom_getfloat(argv) : 9);" % (A, B),
         "1=arg1:7 2=arg0:9"),
        ("an argument the class ignores for a constant", "synsc_c", DEF, "(void)f; pd_float(%s, 1.5);" % A, "1=const:1.5"),
        ("an argument the class ignores and no value at all", "synsc_d", DEF, "(void)f;", None),
        ("a lower bound the constructor applies", "synsc_f", DEF, "pd_float(%s, f < 0 ? 0 : f);" % A, "1=arg0:0:min0"),
        ("the fourth and fifth arguments (`scale~` takes five)", "synsc_g", GIMME,
         "pd_float(%s, argc > 3 ? atom_getfloat(argv + 3) : 2); pd_float(%s, argc > 4 ? atom_getfloat(argv + 4) : 3);" % (A, B),
         "1=arg3:2 2=arg4:3"),
        ("the last argument wherever it is (`glide~` keeps the last float)", "synsc_h", GIMME,
         "t_float v = 4; for (int i = 0; i < argc; i++) v = atom_getfloat(argv + i); pd_float(%s, v);" % A, "1=arglast:4"),
        ("the last argument raised to a minimum", "synsc_i", GIMME,
         "t_float v = 4; for (int i = 0; i < argc; i++) v = atom_getfloat(argv + i); pd_float(%s, v < 1 ? 1 : v);" % A,
         "1=arglast:4:min1"),
        ("a constant of a constructor that fails for more than one argument (ELSE's pm6~)", "synsc_l", GIMME,
         "if (argc > 1) return 0; pd_float(%s, 1);" % A, "1=const:1"),
        ("an argument of a constructor that fails for more than two", "synsc_m", GIMME,
         "if (argc > 2) return 0; pd_float(%s, argc > 1 ? atom_getfloat(argv + 1) : 6);" % A, "1=arg1:6"),
        ("a constant of a constructor that fails for any argument", "synsc_n", GIMME,
         "if (argc) return 0; pd_float(%s, 2.5);" % A, "1=const:2.5"),
        ("the floats after a symbol, the first creation type (cyclone's `buffir~`), and a constant", "synsc_o", SYMDEF,
         "(void)s; pd_float(%s, f); pd_float(%s, 3);" % (A, B), "1=ctor 2=const:3"),
    ]
    for what, name, ctor, body, want in cases:
        rc, out = scalar_class(name, ctor, body)
        check("inlet_scalars of %s: %s" % (what, want), rc == 0 and scalars_line(out) == want, (rc, out))
    # a value the runs do not explain is the constructor's own (`ctor`), beside an explained inlet
    rc, out = scalar_class("synsc_e", DEF, "pd_float(%s, f * 2); pd_float(%s, f);" % (A, B))
    check("a value that is neither an argument nor a constant is the constructor's own: 1=ctor 2=arg0:0",
          rc == 0 and scalars_line(out) == "1=ctor 2=arg0:0", (rc, out))
    # the second argument, else the first: the last argument of up to two, which neither `arg<j>` nor `arglast` says
    rc, out = scalar_class("synsc_j", GIMME,
                           "pd_float(%s, argc > 1 ? atom_getfloat(argv + 1) : argc > 0 ? atom_getfloat(argv) : 0);" % A)
    check("the last of the first two arguments is the constructor's own (it is not the last argument for more): 1=ctor",
          rc == 0 and scalars_line(out) == "1=ctor", (rc, out))
    # truncated arguments (`rand.f~`'s atom_getintarg) and a raise above a bound the edge runs do not fit
    rc, out = scalar_class("synsc_k", DEF, "pd_float(%s, (int)f); pd_float(%s, f > 5 ? 5 : f);" % (A, B))
    check("a truncated argument and an upper clamp are the constructor's own: 1=ctor 2=ctor",
          rc == 0 and scalars_line(out) == "1=ctor 2=ctor", (rc, out))
    exe = driver("synsc_e", "synsc_e_setup", scalar_source("synsc_e", DEF, "pd_float(%s, f * 2); pd_float(%s, f);" % (A, B)))
    # a compiled patch's let kinds: a `k` inlet is filled with the scalar the constructor left (2 * 2.5), whatever the
    # host wrote into its vector; an `s` inlet reads the vector the host gave (zero)
    rows = run(exe, ["setup", "newlets sks synsc_e 2.5", "dsp 0", "tick 0 2"])
    check("a `k` inlet reads the constructor's scalar (synsc_e 2.5: 5)", block(rows) == [5.0] * 64, block(rows)[:4])
    rows = run(exe, ["setup", "newlets sss synsc_e 2.5", "dsp 0", "tick 0 1"])
    check("an `s` inlet reads its input vector (0)", block(rows) == [0.0] * 64, block(rows)[:4])
    rows = run(exe, ["setup", "newlets sks synsc_e 2.5", "msg 0 1 float 7", "dsp 0", "tick 0 1"])
    check("a float the inlet receives later is its scalar from then on (7)", block(rows) == [7.0] * 64, block(rows)[:4])
    rows = run(exe, ["setup", "newlets scs synsc_e 2.5", "dsp 0", "tick 0 1"])
    check("a `k` or `s` where the instance has another let kind is a let shape that differs (inert)",
          any(r[0] == "post" and "let shape differs" in " ".join(r) for r in rows) and block(rows) == [0.0] * 64, rows)
    # the runtime's description holds the float a signal inlet received, per inlet; a class that sends none has no line
    exe = driver("synsc_max", "synsc_max_setup", scalar_source("synsc_max", DEF, "pd_float(%s, f);" % A))
    rows = run(exe, ["setup", "new synsc_max 5", "describe 0"])
    check("the runtime describes the scalar of a signal inlet the constructor gave a float", ["inlet_scalar 1 5"] == [
        r[1] for r in rows if r[0] == "d" and r[1].startswith("inlet_scalar")], rows)
    rows = run(driver("synsc_none", "synsc_none_setup", scalar_source("synsc_none", DEF, "(void)f;")),
               ["setup", "new synsc_none", "describe 0"])
    check("a class that gives no inlet a float has no inlet_scalar line", not [r for r in rows if "inlet_scalar" in " ".join(r)], rows)
    # the driver feeds an unconnected inlet its scalar, and an `in` line replaces it
    rows = run(exe, ["setup", "new synsc_max 5", "dsp 0", "tick 0 1"])
    check("synsc_max 5 with its second inlet unconnected compares with 5", block(rows) == [5.0] * 64, block(rows)[:4])
    rows = run(exe, ["setup", "new synsc_max", "dsp 0", "tick 0 1"])
    check("synsc_max with no argument compares with 0", block(rows) == [0.0] * 64, block(rows)[:4])
    rows = run(exe, ["setup", "new synsc_max 5", "in 0 1 const 2", "dsp 0", "tick 0 1"])
    check("an input fed to the second inlet replaces the scalar", block(rows) == [2.0] * 64, block(rows)[:4])


def test_sends_synthetic():
    """The `sends` line and the list outlets the generator measures, on synthetic classes written here: a list method that
    sends one float per element, an `anything` method and a list-typed inlet's method are unbounded; a float to an inlet that
    is not a method's that sends is refused; a list outlet carries its length (`c:list<N>`, 1..64 atoms of one constant), and
    an untyped outlet is `c:list1` when it sends one atom for every message of at most one atom. `choice`'s committed line is
    `list=0:1` and nothing for its other methods."""
    d = g.parse_desc(os.path.join(g.POOL_DIR, "choice.desc"))
    check("sends: choice's list sends one float; add, clear and print send nothing",
          d["sends"] == "list=0:1 add=none clear=none print=none", d["sends"])
    head = '#include "m_pd.h"\nstatic t_class *%s_class;\ntypedef struct _%s { t_object x_obj; } t_%s;\n'
    path = os.path.join(work_dir(), "synlist.c")
    with open(path, "w") as f:
        f.write(head % (("synlist",) * 3) + 'static void *synlist_new(void) { t_synlist *x = (t_synlist *)pd_new(synlist_class); '
                'outlet_new(&x->x_obj, &s_float); return x; }\n'
                'static void synlist_list(t_synlist *x, t_symbol *s, int n, t_atom *a) { int i; for (i = 0; i < n; i++) '
                'outlet_float(x->x_obj.ob_outlet, atom_getfloat(a + i)); }\n'
                'static void synlist_bang(t_synlist *x) { outlet_float(x->x_obj.ob_outlet, 1); }\n'
                'void synlist_setup(void) { synlist_class = class_new(gensym("synlist"), (t_newmethod)synlist_new, 0, sizeof(t_synlist), 0, 0); '
                'class_addlist(synlist_class, synlist_list); class_addbang(synlist_class, synlist_bang); }\n')
    r = gen_text("synlist", ["--class", "synlist", "--setup", "synlist_setup", "--src", path])
    check("sends: a list method that sends one message per element is unbounded",
          r.returncode == 0 and "sends              bang=0:1 list=0:unbounded\n" in r.stdout, r.stdout)
    path = os.path.join(work_dir(), "synright.c")
    with open(path, "w") as f:
        f.write(head % (("synright",) * 3) + 'static void *synright_new(void) { t_synright *x = (t_synright *)pd_new(synright_class); '
                'outlet_new(&x->x_obj, &s_float); inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_float, &s_float); return x; }\n'
                'static void synright_float(t_synright *x, t_float f) { outlet_float(x->x_obj.ob_outlet, f); }\n'
                'void synright_setup(void) { synright_class = class_new(gensym("synright"), (t_newmethod)synright_new, 0, '
                'sizeof(t_synright), 0, 0); class_addfloat(synright_class, synright_float); }\n')
    r = gen_text("synright", ["--class", "synright", "--setup", "synright_setup", "--src", path])
    check("sends: a float to an inlet that is not a method's and sends is refused, naming the inlet and the outlet",
          r.returncode == 1 and "externals: synright: refused: a float to inlet 1 sends from outlet 0" in r.stdout, r.stdout)
    for stem, body, want in (
            ("synl3", "outlet_list(x->x_obj.ob_outlet, 0, 3, a)", "outlets            c:list3\n"),
            ("synl64", "outlet_list(x->x_obj.ob_outlet, 0, 64, a)", "outlets            c:list64\n"),
            ("synl65", "outlet_list(x->x_obj.ob_outlet, 0, 65, a)", "a list outlet whose length is 65 atoms"),
            ("synl1", "outlet_list(x->x_obj.ob_outlet, 0, 1, a)", "outlets            c:list1\n"),
            ("synl0", "outlet_list(x->x_obj.ob_outlet, 0, 0, a)", "a list outlet whose length is 0 atoms"),
            ("synlvar", "outlet_list(x->x_obj.ob_outlet, 0, f > 1 ? 3 : 2, a)", "a list outlet whose length is 2/3 atoms"),
            ("synlnone", "(void)a", "a list outlet whose length is never sent")):
        path = os.path.join(work_dir(), stem + ".c")
        with open(path, "w") as f:
            f.write(head % ((stem,) * 3) + 'static t_atom a[65];\n'
                    'static void *%s_new(void) { t_%s *x = (t_%s *)pd_new(%s_class); outlet_new(&x->x_obj, &s_list); return x; }\n'
                    'static void %s_float(t_%s *x, t_float f) { int i; for (i = 0; i < 65; i++) SETFLOAT(a + i, f); %s; (void)x; }\n'
                    'void %s_setup(void) { %s_class = class_new(gensym("%s"), (t_newmethod)%s_new, 0, sizeof(t_%s), 0, 0); '
                    'class_addfloat(%s_class, %s_float); }\n'
                    % ((stem,) * 4 + (stem, stem, body) + (stem,) * 7))
        r = gen_text(stem, ["--class", stem, "--setup", stem + "_setup", "--src", path])
        refused = want.startswith("a list")
        check("list outlets: a %s sends %s" % (stem, "refused, naming the class and the length" if refused else "its length in the token"),
              (r.returncode == 1 and "externals: %s: refused: outlet 0 is %s" % (stem, want) in r.stdout) if refused
              else (r.returncode == 0 and want in r.stdout), r.stdout)
    # `m` is the number of atoms the list method got (at least 1), `held` set once a list of two or more came
    template = ('#include "m_pd.h"\nstatic t_class *STEM_class;\ntypedef struct _STEM { t_object x_obj; } t_STEM;\n'
                'static t_atom a[65];\nstatic int held;\n'
                'static void *STEM_new(void) { t_STEM *x = (t_STEM *)pd_new(STEM_class); outlet_new(&x->x_obj, 0); return x; }\n'
                'static void STEM_list(t_STEM *x, t_symbol *s, int n, t_atom *argv) { int i, m = n ? n : 1; '
                'for (i = 0; i < 65; i++) SETFLOAT(a + i, 1); BODY; (void)s; (void)argv; }\n'
                'static void STEM_bang(t_STEM *x) { STEM_list(x, &s_list, 1, a); }\n'
                'void STEM_setup(void) { STEM_class = class_new(gensym("STEM"), (t_newmethod)STEM_new, 0, sizeof(t_STEM), 0, 0); '
                'class_addbang(STEM_class, STEM_bang); class_addlist(STEM_class, STEM_list); }\n')
    out_list = lambda n: "outlet_list(x->x_obj.ob_outlet, 0, %s, a)" % n
    out_float = "outlet_float(x->x_obj.ob_outlet, 1)"
    for stem, body, want in (
            ("synu1", out_list("m"), "outlets            c:list1\n"),
            ("synu2", out_float, "outlets            c:list1\n"),
            ("synu3", out_list(2), "outlets            c:anything\n"),
            ("synu4", "if (m > 1) %s; else %s" % (out_list(2), out_float), "outlets            c:list1\n"),
            ("synu5", "if (m > 1) held = 1; if (held) %s; else %s" % (out_list(2), out_float), "outlets            c:list1\n"),
            ("synu6", "if (m > 1) %s; else %s" % (out_list(2), out_list(0)), "outlets            c:anything\n")):
        path = os.path.join(work_dir(), stem + ".c")
        with open(path, "w") as f:
            f.write(template.replace("STEM", stem).replace("BODY", body))
        r = gen_text(stem, ["--class", stem, "--setup", stem + "_setup", "--src", path])
        check("untyped outlets: %s -> %s" % (stem, want.split()[-1]), r.returncode == 0 and want in r.stdout, r.stdout)
    head = ('#include "m_pd.h"\nstatic t_class *STEM_class;\ntypedef struct _STEM { t_object x_obj; } t_STEM;\n'
            'static void *STEM_new(void) { t_STEM *x = (t_STEM *)pd_new(STEM_class); outlet_new(&x->x_obj, &s_float);%s return x; }\n'
            'static void STEM_each(t_STEM *x, t_symbol *s, int n, t_atom *a) { int i; outlet_float(x->x_obj.ob_outlet, 1); '
            'for (i = 0; i < n; i++) outlet_float(x->x_obj.ob_outlet, atom_getfloat(a + i)); (void)s; }\n')
    for stem, extra, add, want in (
            ("synany", "", "class_addanything(STEM_class, STEM_each);", "sends              anything=0:unbounded\n"),
            ("synlst", " inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_list, gensym(\"lst1\"));",
             "class_addmethod(STEM_class, (t_method)STEM_each, gensym(\"lst1\"), A_GIMME, 0);", "sends              lst1=0:unbounded\n")):
        path = os.path.join(work_dir(), stem + ".c")
        with open(path, "w") as f:
            f.write((head % extra).replace("STEM", stem) + 'void %s_setup(void) { %s_class = class_new(gensym("%s"), '
                    '(t_newmethod)%s_new, 0, sizeof(t_%s), 0, 0); %s }\n' % (stem, stem, stem, stem, stem, add.replace("STEM", stem)))
        r = gen_text(stem, ["--class", stem, "--setup", stem + "_setup", "--src", path])
        check("sends: %s's %s sends one message per argument and is unbounded" % (
            stem, "`anything` method" if stem == "synany" else "list-typed inlet method"),
              r.returncode == 0 and want in r.stdout, r.stdout)


def test_selectors_and_float_lists():
    """Selectors the descriptor cannot write as they are and float outlets that send lists, on synthetic classes written
    here. An empty selector (`gensym("")`) is `""` and one holding a form feed (`gensym("\\f")`) `\\x0c`, in the inlets, the
    methods and the `sends` entries, every method kept in its place (the methods after the form feed too). A float outlet
    (`outlet_new(.., &s_float)`) that sends lists of 5 atoms is `c:list5`; one that sends both floats and lists is
    refused, naming the outlet and the lengths."""
    head = '#include "m_pd.h"\nstatic t_class *STEM_class;\ntypedef struct _STEM { t_object x_obj; } t_STEM;\n'
    path = os.path.join(work_dir(), "synsel.c")
    with open(path, "w") as f:
        f.write(head.replace("STEM", "synsel") +
                'static void *synsel_new(void) { t_synsel *x = (t_synsel *)pd_new(synsel_class); outlet_new(&x->x_obj, &s_float); '
                'inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_float, gensym("\\f")); '
                'inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_symbol, gensym("")); return x; }\n'
                'static void synsel_float(t_synsel *x, t_float f) { outlet_float(x->x_obj.ob_outlet, f); }\n'
                'static void synsel_ff(t_synsel *x, t_float f) { (void)x; (void)f; }\n'
                'static void synsel_sym(t_synsel *x, t_symbol *s) { (void)x; (void)s; }\n'
                'void synsel_setup(void) { synsel_class = class_new(gensym("synsel"), (t_newmethod)synsel_new, 0, '
                'sizeof(t_synsel), 0, 0); class_addfloat(synsel_class, synsel_float); '
                'class_addmethod(synsel_class, (t_method)synsel_ff, gensym("\\f"), A_FLOAT, 0); '
                'class_addmethod(synsel_class, (t_method)synsel_sym, gensym(""), A_SYMBOL, 0); '
                'class_addmethod(synsel_class, (t_method)synsel_ff, gensym("set"), A_FLOAT, 0); }\n')
    r = gen_text("synsel", ["--class", "synsel", "--setup", "synsel_setup", "--src", path])
    for want in ('inlets             c c:\\x0c c:""\n', 'methods            float \\x0c(f) ""(s) set(f)\n',
                 'sends              float=0:1 \\x0c=none ""=none set=none\n'):
        check("selectors: %s" % want.split()[0], r.returncode == 0 and want in r.stdout, r.stdout)
    path = os.path.join(work_dir(), "synfl.c")
    for stem, body, want in (
            ("synfl5", "outlet_list(x->x_obj.ob_outlet, &s_list, 5, a)", "outlets            c:list5\n"),
            ("synflmix", "if (f > 1) outlet_float(x->x_obj.ob_outlet, f); else outlet_list(x->x_obj.ob_outlet, &s_list, 2, a)",
             "externals: synflmix: refused: outlet 0 is a float outlet that sends messages of 1/2 atoms")):
        path = os.path.join(work_dir(), stem + ".c")
        with open(path, "w") as f:
            f.write(head.replace("STEM", stem) + 'static t_atom a[5];\n'
                    'static void *STEM_new(void) { t_STEM *x = (t_STEM *)pd_new(STEM_class); outlet_new(&x->x_obj, &s_float); '
                    'return x; }\n'
                    'static void STEM_float(t_STEM *x, t_float f) { int i; for (i = 0; i < 5; i++) SETFLOAT(a + i, f); BODY; }\n'
                    'void STEM_setup(void) { STEM_class = class_new(gensym("STEM"), (t_newmethod)STEM_new, 0, sizeof(t_STEM), 0, 0); '
                    'class_addfloat(STEM_class, STEM_float); }\n'.replace("STEM", stem).replace("BODY", body))
        r = gen_text(stem, ["--class", stem, "--setup", stem + "_setup", "--src", path])
        refused = want.startswith("externals:")
        check("float outlets: %s %s" % (stem, "refused" if refused else "-> " + want.split()[-1]),
              (r.returncode == 1 if refused else r.returncode == 0) and want in r.stdout, r.stdout)


def read_provenance():
    """(path, upstream path, commit, sha256, licence) of each PROVENANCE line."""
    with open(os.path.join(g.EXT, "PROVENANCE")) as f:
        return [[c.strip() for c in ln.split(" | ")] for ln in f.read().splitlines() if ln.strip() and not ln.startswith("#")]


GPL_NOTICE = "GNU General Public License"
# The headers of externals/include that are the runtime's own declarations of Pd's internal headers, not copies of Pd's
EXTRT_HEADERS = ("externals/include/m_imp.h", "externals/include/g_canvas.h")
# pdlang's own sources under externals/src, each a wrapper that includes a vendored file (named beside it), not a copy
OWN_SOURCES = {"externals/src/pd/bonk~_nofile.c": "externals/src/pd/bonk~.c"}


def test_provenance():
    lines = read_provenance()
    bad = [p[0] for p in lines if len(p) != 5 or not os.path.exists(os.path.join(ROOT, p[0])) or g.sha256(os.path.join(ROOT, p[0])) != p[3]]
    check("PROVENANCE: every line has five fields and the sha256 of the file it names", not bad and lines, bad)
    listed = {p[0] for p in lines}
    vendored = set()
    for top in ("externals/src", "externals/include", "externals/licenses"):
        for d, _, fs in os.walk(os.path.join(ROOT, top)):
            vendored |= {os.path.relpath(os.path.join(d, f), ROOT) for f in fs}
    vendored -= set(EXTRT_HEADERS) | set(OWN_SOURCES)
    check("PROVENANCE: every vendored file has a line", vendored <= listed, sorted(vendored - listed))
    check("PROVENANCE: the runtime's own headers are pdlang's, not vendored", not listed & set(EXTRT_HEADERS),
          sorted(listed & set(EXTRT_HEADERS)))
    wrap = [w for w, inc in OWN_SOURCES.items() if w in listed or inc not in listed or not os.path.exists(os.path.join(ROOT, w))
            or '#include "%s"' % os.path.basename(inc) not in open(os.path.join(ROOT, w)).read()]
    check("PROVENANCE: each own wrapper source exists, has no line and includes a listed vendored file", not wrap, wrap)
    check("PROVENANCE: every line names a licence", all(len(p) == 5 and p[4] for p in lines), [p[0] for p in lines if len(p) < 5 or not p[4]])
    pd_lines = [p for p in lines if len(p) == 5]
    check("PROVENANCE: every vendored file is Pd's, at the one commit", pd_lines and {p[2] for p in pd_lines} == {g.PD_COMMIT},
          [p[0] for p in pd_lines if p[2] != g.PD_COMMIT])
    bad = []
    for p in lines:
        if not p[0].startswith("externals/src/") or len(p) != 5:
            continue
        with open(os.path.join(ROOT, p[0]), errors="replace") as f:
            if GPL_NOTICE in f.read():
                bad.append(p[0])
    check("PROVENANCE: no vendored source names the GPL (every one is under Pd's licence or its own notice)", not bad, bad)
    srcs = {os.path.join("externals", m["src"]) for m in g.MANIFEST.values()}
    check("PROVENANCE: every MANIFEST source is vendored and listed, or an own wrapper of one",
          srcs - set(OWN_SOURCES) <= listed, sorted(srcs - set(OWN_SOURCES) - listed))


def test_descriptors():
    have = sorted(f[:-5] for f in os.listdir(g.POOL_DIR) if f.endswith(".desc"))
    check("descriptors: the committed set is the MANIFEST (%d classes)" % len(g.MANIFEST), have == sorted(g.MANIFEST), have)
    prov = {p[0]: p for p in read_provenance()}
    bad = []
    for name, m in g.MANIFEST.items():
        # a class built through an own wrapper names the vendored file it includes (its `vendored` key)
        own = OWN_SOURCES.get("externals/" + m["src"])
        vendored = m.get("vendored", m["src"])
        p = prov.get("externals/" + vendored)
        library = g.parse_desc(os.path.join(g.POOL_DIR, name + ".desc"))["library"] if name in have else ""
        if not p or p[1].split(",")[0] != m["up"] or p[2] != m["commit"] \
                or library.split()[:3] != [m["lib"], m["commit"], m["up"]] \
                or "sha256 " + p[3] not in library or g.sha256(src(vendored)) != p[3] \
                or own not in (None, "externals/" + vendored):
            bad.append(name)
    check("descriptors: each class's source is the PROVENANCE line's file (upstream path, commit, sha256), as its descriptor says", not bad, bad)
    check("descriptors: every MANIFEST class has a kind of a library manifest's",
          all(m["kind"] in g.MANIFEST_KINDS for m in g.MANIFEST.values()), {n: m.get("kind") for n, m in g.MANIFEST.items()})


def rust_keys():
    """The (key, format) pairs of the compiler's `KEYS` table (crates/pdlang-control/src/control/ext.rs)."""
    text = open(os.path.join(ROOT, "crates", "pdlang-control", "src", "control", "ext.rs")).read()
    m = re.search(r"const KEYS: \[\(&str, u32\); \d+\] = \[(.*?)\];", text, re.S)
    assert m, "no KEYS table in ext.rs"
    return [(k, int(n)) for k, n in re.findall(r'\("(\w+)",\s*(\d+)\)', m.group(1))]


def test_format_line():
    keys = rust_keys()
    check("format: ext.rs's KEYS table is read (%d keys, `format` among them)" % len(keys),
          len(keys) > 20 and ("format", 1) in keys, keys)
    later = {k: n for k, n in keys if n > 1}
    read = {k: n for k, n in g.LATER_KEYS.items() if k not in g.UNREAD_KEYS}
    check("format: LATER_KEYS but UNREAD_KEYS is ext.rs's keys of a format above 1", later == read, (later, read))
    top = max(n for _, n in keys)
    check("format: each of UNREAD_KEYS is of a format past the reader's last (%d), a `tables method` line of one it reads"
          % top, all(g.LATER_KEYS[k] > top for k in g.UNREAD_KEYS) and g.TABLES_METHOD_FORMAT <= top
          and g.LOG2_FORMAT <= top and not any(k in dict(keys) for k in g.UNREAD_KEYS), (g.UNREAD_KEYS, top))
    text = open(os.path.join(ROOT, "crates", "pdlang-control", "src", "control", "ext.rs")).read()
    fmax = int(re.search(r"const FORMAT_MAX: u32 = (\d+);", text).group(1))
    sel_fmt = int(re.search(r"const OUTSHAPES_SEL_FORMAT: u32 = (\d+);", text).group(1))
    all_fmt = int(re.search(r"const SYMATOMS_ALL_FORMAT: u32 = (\d+);", text).group(1))
    whole_fmt = int(re.search(r"const ECHOPARTS_WHOLE_FORMAT: u32 = (\d+);", text).group(1))
    bang_fmt = int(re.search(r"const STORED_BANG_FORMAT: u32 = (\d+);", text).group(1))
    dealt_fmt = int(re.search(r"const SYMATOMS_DEALT_FORMAT: u32 = (\d+);", text).group(1))
    list_fmt = int(re.search(r"const ECHOPARTS_LIST_FORMAT: u32 = (\d+);", text).group(1))
    row_fmt = int(re.search(r"const TABLE_LETS_FORMAT: u32 = (\d+);", text).group(1))
    check("format: a `tables method ... atoms` line (format %d) is of a format ext.rs reads (FORMAT_MAX %d, the newest "
          "of its KEYS' newest, its `outshapes` selector classes', its `symatoms` `*` entries' and those beside a rule "
          "that places the atoms, its whole `echoparts` lines', those beside a `list` rule, its `stored bang` lines' "
          "and its `variadic table` rows' with parts)" % (g.TABLES_ATOMS_FORMAT, fmax),
          g.TABLES_ATOMS_FORMAT <= fmax == max(top, sel_fmt, all_fmt, whole_fmt, bang_fmt, dealt_fmt, list_fmt, row_fmt),
          (g.TABLES_ATOMS_FORMAT, fmax, top, sel_fmt, all_fmt, whole_fmt, bang_fmt, dealt_fmt, list_fmt, row_fmt))
    for value, want in [("table [- in c out c] [1 in c out c c heap 48]", row_fmt), ("table [- in c out c] [* in c out c]", row_fmt),
                        ("table [- in c out c] [1 in c out c]", None)]:
        got = g.desc_text([("class", "x"), ("variadic", value)]).splitlines()[0]
        check("format: `variadic %s` puts %s first" % (value, "`format %d`" % want if want else "no format line"),
              got == ("%-19s%d" % ("format", want) if want else "%-19s%s" % ("class", "x")), got)
    for rule, slots, want in [("list=deal", "list=*", dealt_fmt), ("list=groups:1:1", "anything=*", dealt_fmt),
                              ("float=each:0 list=split:0:1@0=0:0", "symbol=0 list=*", dealt_fmt),
                              ("list=deal", "symbol=0", dict(keys)["symatoms"]), ("list=each:0", "list=*", all_fmt)]:
        got = g.desc_text([("class", "x"), ("listsends", rule), ("symatoms", slots)]).splitlines()[0]
        check("format: `symatoms %s` beside `listsends %s` puts `format %d` first" % (slots, rule, want),
              got == "%-19s%d" % ("format", want), got)
    for key, line, want in [("echoparts", "* whole", whole_fmt), ("echoparts", "*", whole_fmt),
                            ("echoparts", "1 whole", whole_fmt), ("echoparts", "0 1", dict(keys)["echoparts"]),
                            ("stored", "bang 0=0,0=1 args", bang_fmt), ("stored", "call *=* bang", dict(keys)["stored"])]:
        got = g.desc_text([("class", "x"), (key, line)]).splitlines()[0]
        check("format: `%s %s` puts `format %d` first" % (key, line, want), got == "%-19s%d" % ("format", want), got)
    for rule, want in [("list=one:0|1", list_fmt), ("float=each:0 list=each:0", list_fmt), ("float=each:0", whole_fmt)]:
        got = g.desc_text([("class", "x"), ("listsends", rule), ("echoparts", "0 1 whole")]).splitlines()[0]
        check("format: `echoparts 0 1 whole` beside `listsends %s` puts `format %d` first" % (rule, want),
              got == "%-19s%d" % ("format", want), got)
    check("format: an `outshapes` selector class is of ext.rs's format (%d) in the generator" % sel_fmt,
          g.OUTSHAPES_SEL_FORMAT == sel_fmt, (g.OUTSHAPES_SEL_FORMAT, sel_fmt))
    check("format: a `symatoms` entry `<slot>=*` is of ext.rs's format (%d) in the generator" % all_fmt,
          g.SYMATOMS_ALL_FORMAT == all_fmt, (g.SYMATOMS_ALL_FORMAT, all_fmt))
    for line, want in [("0=bang:-,(s):-", sel_fmt), ("0=(n):f1", sel_fmt),
                       ("0=list:f32", dict(keys)["outshapes"])]:
        got = g.desc_text([("class", "x"), ("outshapes", line)]).splitlines()[0]
        check("format: an `outshapes` line `%s` puts `format %d` first" % (line, want), got == "%-19s%d" % ("format", want),
              got)
    got = g.desc_text([("class", "x"), ("letshapes", "arg0=1 in c out c heap 0 sends bang=0:1 outshapes 0=(s):-")])
    check("format: a `letshapes` row with a selector class puts `format %d` first" % sel_fmt,
          got.splitlines()[0] == "%-19s%d" % ("format", sel_fmt), got)
    today = [(k, "v") for k, _ in keys if k != "format" and k not in g.LATER_KEYS]
    text = g.desc_text(today)
    check("format: a descriptor of today's keys has no `format` line",
          not any(ln.split()[0] == "format" for ln in text.splitlines()) and len(text.splitlines()) == len(today), text)
    formats = {n: g.parse_desc(os.path.join(g.POOL_DIR, n)).get("format") for n in sorted(os.listdir(g.POOL_DIR))
               if n.endswith(".desc")}
    later = {n: f for n, f in formats.items() if f is not None}
    check("format: the committed descriptors with a `format` line are sigmund~'s and fiddle~'s, format 11 (their "
          "`heap_shape` lines), and pique's, format %d (its `tables method list atoms` line)" % g.TABLES_ATOMS_FORMAT,
          later == {"fiddle~.desc": "11", "pique.desc": str(g.TABLES_ATOMS_FORMAT), "sigmund~.desc": "11"}, later)
    saved = dict(g.LATER_KEYS)
    try:
        g.LATER_KEYS.clear()
        g.LATER_KEYS["laterkey"] = 2
        text = g.desc_text([("class", "x"), ("laterkey", "1")])
        check("format: a key of format 2 puts `format 2` first", text.splitlines()[0] == "%-19s2" % "format", text)
    finally:
        g.LATER_KEYS.clear()
        g.LATER_KEYS.update(saved)


def gen_text(name, rows_args):
    return g.sh([sys.executable, "-I", os.path.join(HERE, "ext_descgen.py")] + rows_args)


def test_generator():
    out = os.path.join(work_dir(), "desc_out")
    r = gen_text("all", ["--all", "--out", out])
    same = r.returncode == 0
    for name in g.MANIFEST:
        a = open(os.path.join(out, name + ".desc")).read() if os.path.exists(os.path.join(out, name + ".desc")) else None
        b = open(os.path.join(g.POOL_DIR, name + ".desc")).read()
        check("--all regenerates %s.desc byte for byte" % name, same and a == b)
    r = gen_text("check", ["--check"])
    want = {"lrshift~": ("s", "s"), "bob~": ("sss", "s"), "choice": ("c", "c"), "loop~": ("ss", "ss"),
            "sigmund~": ("s", "cc"), "fiddle~": ("s", "cccc"), "bonk~": ("s", "cc"),
            "pique": ("c", "c")}
    ok = r.returncode == 0 and set(want) == set(g.MANIFEST) and all(
        "check %s: inlets %s outlets %s ok" % (n, i, o) in r.stdout for n, (i, o) in want.items())
    check("--check: every descriptor (%d) equals the lets real libpd creates" % len(want), ok, r.stdout)
    r = gen_text("tamper", ["--check", "--desc-dir", os.path.join(TD, "tampered")])
    check("--check fails on a tampered descriptor and names the class and the let",
          r.returncode != 0 and "bob~: MISMATCH inlet 0" in r.stdout, r.stdout)


def test_shapes():
    """The committed table of `bonk~`'s creation shapes, which ext_tests.rs holds the compiler's rule to, is what the
    generator measures."""
    r = g.sh([sys.executable, "-I", os.path.join(HERE, "ext_descgen.py"), "--shapes", "bonk~"])
    want = open(os.path.join(ROOT, "crates", "pdlang-control", "testdata", "extbonk", "shapes.tsv")).read()
    diff = [(a, b) for a, b in zip(r.stdout.splitlines(), want.splitlines()) if a != b]
    check("--shapes bonk~: the crate's extbonk/shapes.tsv, the %d creation shapes of the MANIFEST" % len(g.MANIFEST["bonk~"]["shapes"]),
          r.returncode == 0 and r.stdout == want, diff or r.stdout[-400:])


def test_refusals():
    byo =lambda cls, setup, f, *a: gen_text(cls, ["--class", cls, "--setup", setup, "--src", os.path.join(TD, f)] + list(a))
    r = byo("synvar", "synvar_setup", "synvar.c", "--args", "1", "--args", "2", "--args", "4")
    check("variadic class: outlets fitted as arg0 + 0", r.returncode == 0 and "variadic           outlets = arg0 + 0" in r.stdout, r.stdout)
    r = byo("synsq", "synsq_setup", "synsq.c", "--args", "1", "--args", "2", "--args", "3")
    check("variadic class with no fitting form: the measured table", r.returncode == 0 and "variadic           table [1]" in r.stdout, r.stdout)
    rows = " ; ".join("[%d] in c out %s" % (k, " ".join(["c:float"] * (k * k))) for k in (1, 2, 3))
    check("a table holds one row per vector, and a control class's `sends` is measured at the first vector's shape",
          re.search(r"^variadic +table %s$" % re.escape(rows), r.stdout, re.M)
          and re.search(r"^sends +\(none\)$", r.stdout, re.M), r.stdout)
    # pak's shape: one inlet per argument (two with none), a bang sends the list of them, and the constructor allocates 64
    # bytes per inlet (a heap no one rule over the three vectors fits)
    path = os.path.join(work_dir(), "synpk.c")
    with open(path, "w") as f:
        f.write('#include "m_pd.h"\nstatic t_class *synpk_class;\n'
                'typedef struct _synpk { t_object x_obj; int x_n; t_float x_v[8]; t_atom x_a[8]; void *x_h; } t_synpk;\n'
                'static void synpk_bang(t_synpk *x) { int i; for (i = 0; i < x->x_n; i++) SETFLOAT(&x->x_a[i], x->x_v[i]);\n'
                '  outlet_list(x->x_obj.ob_outlet, &s_list, x->x_n, x->x_a); }\n'
                'static void *synpk_new(t_symbol *s, int ac, t_atom *av) { int i; t_synpk *x = (t_synpk *)pd_new(synpk_class);\n'
                '  x->x_n = ac ? (ac < 8 ? ac : 8) : 2; for (i = 0; i < x->x_n; i++) x->x_v[i] = i < ac ? atom_getfloat(av + i) : 0;\n'
                '  for (i = 1; i < x->x_n; i++) floatinlet_new(&x->x_obj, &x->x_v[i]);\n'
                '  x->x_h = getbytes(x->x_n * 64); outlet_new(&x->x_obj, &s_list); return x; }\n'
                'void synpk_setup(void) { synpk_class = class_new(gensym("synpk"), (t_newmethod)synpk_new, 0, '
                'sizeof(t_synpk), 0, A_GIMME, 0); class_addbang(synpk_class, synpk_bang); }\n')
    r = gen_text("synpk", ["--class", "synpk", "--setup", "synpk_setup", "--src", path, "--args", "", "--args", "4 5",
                           "--args", "4 5 6"])
    m = re.search(r"^variadic +table (.*)$", r.stdout, re.M)
    rows = m.group(1).split(" ; ") if m else []
    check("a table's rows of the first vector's shape carry its measured list length, another row its lets as created",
          r.returncode == 0 and re.search(r"^outlets +c:list2$", r.stdout, re.M) and len(rows) == 3
          and rows[0].startswith("[-] in ") and rows[0].endswith(" out c:list2")
          and rows[1] == "[4 5]" + rows[0][3:] and rows[2].startswith("[4 5 6] in ") and rows[2].endswith(" out c:list")
          and re.search(r"^sends +bang=0:1$", r.stdout, re.M), r.stdout)
    heap = re.search(r"^heap_ctor +const (\d+)$", r.stdout, re.M)
    check("a table class's heap rule is fitted at the vectors of the first one's shape (a constant for two inlets)",
          heap is not None and int(heap.group(1)) >= 128, r.stdout)
    # libc's malloc is the runtime's, on its heap: the 256 bytes and the block's 16-byte size header are the constructor's heap
    r = byo("synmalloc", "synmalloc_setup", "synmalloc.c")
    check("a class that calls malloc is described, its block counted in heap_ctor", r.returncode == 0 and
          re.search(r"^heap_ctor +const 272$", r.stdout, re.M), r.stdout)
    # a libc call the runtime does not serve is still refused, naming it (not a link error)
    path = os.path.join(work_dir(), "synstrdup.c")
    with open(path, "w") as f:
        f.write('#include <string.h>\n#include "m_pd.h"\nstatic t_class *synstrdup_class;\n'
                'typedef struct _synstrdup { t_object x_obj; char *x_s; } t_synstrdup;\n'
                'static void *synstrdup_new(void) { t_synstrdup *x = (t_synstrdup *)pd_new(synstrdup_class);\n'
                '  x->x_s = strdup("a"); return x; }\n'
                'void synstrdup_setup(void) { synstrdup_class = class_new(gensym("synstrdup"), (t_newmethod)synstrdup_new, 0, '
                'sizeof(t_synstrdup), 0, 0); }\n')
    r = gen_text("synstrdup", ["--class", "synstrdup", "--setup", "synstrdup_setup", "--src", path])
    check("a class that calls strdup is refused with its symbol, not a link error", r.returncode == 1 and
          r.stdout.strip() == "externals: synstrdup: refused: calls strdup", r.stdout)
    # a constructor that returns a second object of its class in place of the first (ELSE's listspread) is described: the
    # second object is on the heap
    path = os.path.join(work_dir(), "syntwice.c")
    with open(path, "w") as f:
        f.write('#include "m_pd.h"\nstatic t_class *syntwice_class;\n'
                'typedef struct _syntwice { t_object x_obj; t_pd *x_p; } t_syntwice;\n'
                'static void *syntwice_new(void) { t_syntwice *x = (t_syntwice *)pd_new(syntwice_class);\n'
                '  x = (t_syntwice *)pd_new(syntwice_class); outlet_new(&x->x_obj, &s_float); return x; }\n'
                'void syntwice_setup(void) { syntwice_class = class_new(gensym("syntwice"), (t_newmethod)syntwice_new, 0, '
                'sizeof(t_syntwice), 0, 0); }\n')
    r = gen_text("syntwice", ["--class", "syntwice", "--setup", "syntwice_setup", "--src", path])
    check("a constructor that returns its second object is described with that object's outlet",
          r.returncode == 0 and re.search(r"^outlets +c:float$", r.stdout, re.M), r.stdout)


# A class with two proxy inlets after its own: inlet 1 forwards to a proxy struct inside the object (ELSE's changed), inlet 2
# to one pd_new made on the instance's heap (ELSE's selector), both of the class `synprox p`, which stores a float and sends
# twice the stored value on a bang; the object's float method sends the float plus the stored value. `synglob` forwards its
# inlet to a proxy of no instance (a static one), which the runtime refuses.
PROXY_CLASS = r'''#include "m_pd.h"
static t_class *synprox_class, *synglob_class, *synprox_p_class;
struct _synprox;
typedef struct _synprox_p { t_pd p_pd; struct _synprox *p_owner; } t_synprox_p;
typedef struct _synprox { t_object x_obj; t_synprox_p x_in; t_synprox_p *x_heap; t_float x_v; t_outlet *x_out; } t_synprox;
static t_synprox_p glob;
static void synprox_p_float(t_synprox_p *p, t_float f) { p->p_owner->x_v = f; }
static void synprox_p_bang(t_synprox_p *p) { outlet_float(p->p_owner->x_out, 2 * p->p_owner->x_v); }
static void synprox_float(t_synprox *x, t_float f) { outlet_float(x->x_out, f + x->x_v); }
static void *synprox_new(void)
{
    t_synprox *x = (t_synprox *)pd_new(synprox_class);
    x->x_in.p_pd = synprox_p_class; x->x_in.p_owner = x;
    inlet_new(&x->x_obj, &x->x_in.p_pd, 0, 0);
    x->x_heap = (t_synprox_p *)pd_new(synprox_p_class); x->x_heap->p_owner = x;
    inlet_new(&x->x_obj, &x->x_heap->p_pd, 0, 0);
    x->x_out = outlet_new(&x->x_obj, &s_float);
    return x;
}
static void *synglob_new(void)
{
    t_synprox *x = (t_synprox *)pd_new(synglob_class);
    glob.p_pd = synprox_p_class; glob.p_owner = x;
    inlet_new(&x->x_obj, &glob.p_pd, 0, 0);
    x->x_out = outlet_new(&x->x_obj, &s_float);
    return x;
}
void synprox_setup(void)
{
    synprox_p_class = class_new(gensym("synprox p"), 0, 0, sizeof(t_synprox_p), CLASS_PD, 0);
    class_addfloat(synprox_p_class, synprox_p_float);
    class_addbang(synprox_p_class, synprox_p_bang);
    synprox_class = class_new(gensym("synprox"), (t_newmethod)synprox_new, 0, sizeof(t_synprox), 0, 0);
    class_addfloat(synprox_class, synprox_float);
    synglob_class = class_new(gensym("synglob"), (t_newmethod)synglob_new, 0, sizeof(t_synprox), 0, 0);
    class_addfloat(synglob_class, synprox_float);
}
'''


def test_proxy_inlets():
    """An inlet that forwards every message to a proxy the instance owns (inside its object, or on its heap) is described
    with its proxy class's name and methods and the sends of each, and the runtime forwards a message into it to that class's
    method; one that forwards to an object of no instance is refused, naming it (no crash)."""
    path = os.path.join(work_dir(), "synprox.c")
    with open(path, "w") as f:
        f.write(PROXY_CLASS)
    r = gen_text("synprox", ["--class", "synprox", "--setup", "synprox_setup", "--src", path])
    lines = {ln.split(None, 1)[0]: ln.split(None, 1)[1] for ln in r.stdout.splitlines() if ln.strip() and " " in ln}
    check("proxy inlets inside the object and on its heap are described with their class, methods and sends",
          r.returncode == 0 and lines.get("inlets") == "c c c"
          and lines.get("proxy_inlets") == "1=synprox\\x20p:bang,float 2=synprox\\x20p:bang,float"
          and lines.get("sends") == "float=0:1 1:bang=0:1 1:float=none 2:bang=0:1 2:float=none", r.stdout)
    exe = driver("synprox", "synprox_setup", path)
    rows = run(exe, ["setup", "new synprox", "msg 0 1 float 3", "msg 0 0 float 1", "msg 0 2 float 5", "msg 0 1 bang",
                     "msg 0 2 bang"])
    emits = [float(x[5]) for x in rows if x[0] == "emit"]
    check("a message into a proxy inlet reaches its proxy's method (3 stored, 1 + 3 sent; 5 stored, 2 * 5 sent twice)",
          emits == [4.0, 10.0, 10.0] and not [x for x in rows if x[0] == "post"], rows)
    r = gen_text("synglob", ["--class", "synglob", "--setup", "synprox_setup", "--src", path])
    check("an inlet that forwards to an object of no instance is refused, naming it (no crash)",
          r.returncode == 1 and "externals: synglob: refused: inlet_new to another object" in r.stdout, r.stdout)


def test_driver_tables():
    """The driver refuses an instance index past its per-instance tables with an `error` line, and the commands on it do
    nothing, where they wrote past the tables."""
    exe = driver("drvtab", "choice_setup", src("src/pd/choice.c"))
    script = ["setup"] + ["new choice"] * (g.DESCRIBE_INSTANCES + 1)
    k = g.DESCRIBE_INSTANCES
    lines = script + ["dsp %d" % k, "in %d 0 const 1" % k, "tick %d 1" % k, "in 0 999 const 1", "msg %d 0 bang" % k]
    r = subprocess.run([exe], input="\n".join(lines) + "\n", stdout=subprocess.PIPE, text=True)
    rows = [ln.split("\t") for ln in r.stdout.split("\n") if ln]
    errors = [x for x in rows if x[0] == "error"]
    check("an instance past the driver's %d instance tables is an error line on `new`, `dsp`, `in`, `tick` (and an inlet past "
          "its vectors on `in`), no crash" % k,
          len([x for x in rows if x[0] == "new" and x[1].startswith("inst=")]) == k + 1 and len(errors) == 5
          and all("past the driver's tables" in x[1] for x in errors) and rows[-1][0] == "msg", rows[-8:])
    try:
        g.run_script(exe, script + ["dsp %d" % k])
        why = "measured"
    except g.Refused as e:
        why = str(e)
    check("the generator refuses a run in which the driver printed such an error line, its text the reason",
          why.startswith("the descriptor generator's driver: instance %d" % k), why)
    # fmax and sincos are in glibc, wasi-libc and newlib's libm (the image's libm.a of thumbv7em hard float)
    path = os.path.join(work_dir(), "synmath.c")
    with open(path, "w") as f:
        f.write('#define _GNU_SOURCE\n#include <math.h>\n#include "m_pd.h"\nstatic t_class *synmath_class;\n'
                'typedef struct _synmath { t_object x_obj; double x_s, x_c; } t_synmath;\n'
                'static void *synmath_new(void) { t_synmath *x = (t_synmath *)pd_new(synmath_class); double s, c;\n'
                '  sincos(fmax(0.5, 0.25), &s, &c); x->x_s = s; x->x_c = c; return x; }\n'
                'void synmath_setup(void) { synmath_class = class_new(gensym("synmath"), (t_newmethod)synmath_new, 0, sizeof(t_synmath), 0, 0); }\n')
    r = gen_text("synmath", ["--class", "synmath", "--setup", "synmath_setup", "--src", path])
    check("a class that calls fmax and sincos is described, not refused", r.returncode == 0 and "class              synmath" in r.stdout, r.stdout)
    # fmin, remainder, cexpf and a float complex division and multiplication (compiler runtime's __divsc3, __mulsc3)
    # link on the three targets as fmax does
    path = os.path.join(work_dir(), "synmath2.c")
    with open(path, "w") as f:
        f.write('#include <math.h>\n#include <complex.h>\n#include "m_pd.h"\nstatic t_class *synmath2_class;\n'
                'typedef struct _synmath2 { t_object x_obj; float complex x_z; double x_a, x_b; } t_synmath2;\n'
                'static void *synmath2_new(t_floatarg f) { t_synmath2 *x = (t_synmath2 *)pd_new(synmath2_class);\n'
                '  x->x_z = cexpf((1.0f + f * I) / (f - 2.0f * I) * (f + 0.5f * I));\n'
                '  x->x_a = fmin(f, 0.5) + fminf(f, 0.25f);\n'
                '  x->x_b = remainder(f, 0.3) + remainderf(f, 0.7f); return x; }\n'
                'void synmath2_setup(void) { synmath2_class = class_new(gensym("synmath2"), (t_newmethod)synmath2_new, 0, '
                'sizeof(t_synmath2), 0, A_DEFFLOAT, 0); }\n')
    r = gen_text("synmath2", ["--class", "synmath2", "--setup", "synmath2_setup", "--src", path, "--args", "1.5"])
    check("a class that calls fmin, remainder, cexpf and divides and multiplies float complex numbers is described",
          r.returncode == 0 and "class              synmath2" in r.stdout, r.stdout)
    # a compile error inside an included header: the reason is the compiler's error line, not `In file included from`
    hdr = os.path.join(work_dir(), "synhdr.h")
    with open(hdr, "w") as f:
        f.write('#include "synhdr_missing.h"\n')
    path = os.path.join(work_dir(), "synhdr.c")
    with open(path, "w") as f:
        f.write('#include "m_pd.h"\n#include "synhdr.h"\nvoid synhdr_setup(void) { }\n')
    r = gen_text("synhdr", ["--class", "synhdr", "--setup", "synhdr_setup", "--src", path])
    check("a compile error in an included header is refused with the compiler's error line",
          r.returncode == 1 and re.search(r"refused: does not compile: \S*synhdr\.h:1:\d+: fatal error: synhdr_missing\.h", r.stdout),
          r.stdout)


METHODS_CLASS = '''#include <stdio.h>
#include "m_pd.h"
static t_class *%(n)s_class;
static void %(n)s_m(t_object *x, t_floatarg f) { (void)x; (void)f; }
static void %(n)s_dsp(t_object *x, t_signal **sp) { (void)x; dsp_add_zero(sp[0]->s_vec, sp[0]->s_n); }
static void *%(n)s_new(void) { t_object *x = (t_object *)pd_new(%(n)s_class); outlet_new(x, &s_signal); return x; }
void %(n)s_setup(void)
{
    char sel[16];
    int i;
    %(n)s_class = class_new(gensym("%(n)s"), (t_newmethod)%(n)s_new, 0, sizeof(t_object), 0, 0);
    class_addmethod(%(n)s_class, (t_method)%(n)s_dsp, gensym("dsp"), A_CANT, 0);
    for (i = 0; i < %(count)d; i++) {
        snprintf(sel, sizeof sel, "%(names)s", i);
        class_addmethod(%(n)s_class, (t_method)%(n)s_m, gensym(sel), A_FLOAT, 0);
    }
}
'''

# A control class of `count` float methods, each sending its float from the one outlet.
CONTROL_METHODS_CLASS = '''#include <stdio.h>
#include "m_pd.h"
static t_class *%(n)s_class;
static void %(n)s_m(t_object *x, t_floatarg f) { outlet_float(x->ob_outlet, f); }
static void *%(n)s_new(void) { t_object *x = (t_object *)pd_new(%(n)s_class); outlet_new(x, &s_float); return x; }
void %(n)s_setup(void)
{
    char sel[16];
    int i;
    %(n)s_class = class_new(gensym("%(n)s"), (t_newmethod)%(n)s_new, 0, sizeof(t_object), 0, 0);
    for (i = 0; i < %(count)d; i++) {
        snprintf(sel, sizeof sel, "%(names)s", i);
        class_addmethod(%(n)s_class, (t_method)%(n)s_m, gensym(sel), A_FLOAT, 0);
    }
}
'''


def test_method_table():
    """The describe build holds every method of a class of more than 64 (ELSE's pm6~ adds 66), and a setup past its
    table is refused, naming the class, with no descriptor written. A control class of more methods than the describe
    build holds instances (one per method when its sends are measured) is described with all of them."""
    def methods_class(name, count, names, template=METHODS_CLASS):
        path = os.path.join(work_dir(), name + ".c")
        with open(path, "w") as f:
            f.write(template % dict(n=name, count=count, names=names))
        return gen_text(name, ["--class", name, "--setup", name + "_setup", "--src", path])

    caps = {}
    for path, macro in ((g.DRIVER, "MAXI"), (g.EXTRT, "MAX_INST")):
        m = re.search(r"^#define %s (\d+)$" % macro, open(path).read(), re.M)
        caps[macro] = int(m.group(1)) if m else None
    check("DESCRIBE_INSTANCES (%d) fits the driver's MAXI and the describe build's MAX_INST (%s)" % (g.DESCRIBE_INSTANCES, caps),
          None not in caps.values() and g.DESCRIBE_INSTANCES <= min(caps.values()), caps)
    r = methods_class("synctl70", 70, "m%d", CONTROL_METHODS_CLASS)
    lines = {ln.split(None, 1)[0]: ln.split(None, 1)[1] for ln in r.stdout.splitlines() if ln.startswith(("methods ", "sends "))}
    check("a control class of 70 float methods (more than the %d instances of one describe run) is described with all 70 "
          "and the send of each" % g.DESCRIBE_INSTANCES,
          r.returncode == 0 and lines.get("methods") == " ".join("m%d(f)" % i for i in range(70))
          and lines.get("sends") == " ".join("m%d=0:1" % i for i in range(70)), r.stdout)

    r = methods_class("synmeth70", 70, "m%d")
    line = [ln for ln in r.stdout.splitlines() if ln.startswith("methods ")]
    want = " ".join(["dsp(!)"] + ["m%d(f)" % i for i in range(70)])
    check("a signal class of 70 named methods and dsp is described with all 71", r.returncode == 0 and line and line[0].split(None, 1)[1] == want,
          r.stdout)
    # one selector added past the table: each call takes an entry, and the symbol table (256 names) is not what fills
    r = methods_class("synmethfull", g.DESCRIBE_METHODS + 1, "m")
    check("a setup that adds %d method-table entries is refused naming the class, no descriptor written" % (g.DESCRIBE_METHODS + 1),
          r.returncode == 1 and r.stdout.strip().startswith("externals: synmethfull: refused: its setup adds more than the %d "
                                                            "method-table entries" % g.DESCRIBE_METHODS)
          and "method table full" in r.stdout and not re.search(r"^class ", r.stdout, re.M), r.stdout)


def test_dsp_helpers():
    """Pd's dsp_add_zero, dsp_add_copy, dsp_add_plus and dsp_add_scalarcopy in the runtime: a class whose dsp method adds
    only them is described, and its four outlets are zero, its input, twice its input and its scalar."""
    path = os.path.join(work_dir(), "synhelp.c")
    with open(path, "w") as f:
        f.write('#include "m_pd.h"\nstatic t_class *synhelp_class;\n'
                'typedef struct _synhelp { t_object x_obj; t_float x_f, x_k; } t_synhelp;\n'
                'static void *synhelp_new(void) { t_synhelp *x = (t_synhelp *)pd_new(synhelp_class); int i;\n'
                '  x->x_k = 0.25; for (i = 0; i < 4; i++) outlet_new(&x->x_obj, &s_signal); return x; }\n'
                'static void synhelp_dsp(t_synhelp *x, t_signal **sp) { int n = sp[0]->s_n;\n'
                '  dsp_add_zero(sp[1]->s_vec, n); dsp_add_copy(sp[0]->s_vec, sp[2]->s_vec, n);\n'
                '  dsp_add_plus(sp[0]->s_vec, sp[0]->s_vec, sp[3]->s_vec, n); dsp_add_scalarcopy(&x->x_k, sp[4]->s_vec, n); }\n'
                'void synhelp_setup(void) { synhelp_class = class_new(gensym("synhelp"), (t_newmethod)synhelp_new, 0,\n'
                '  sizeof(t_synhelp), 0, 0); CLASS_MAINSIGNALIN(synhelp_class, t_synhelp, x_f);\n'
                '  class_addmethod(synhelp_class, (t_method)synhelp_dsp, gensym("dsp"), A_CANT, 0); }\n')
    r = gen_text("synhelp", ["--class", "synhelp", "--setup", "synhelp_setup", "--src", path])
    check("a class that adds Pd's dsp_add_zero / copy / plus / scalarcopy is described",
          r.returncode == 0 and "outlets            s s s s" in r.stdout, r.stdout)
    exe = driver("synhelp", "synhelp_setup", path, ["-O1"])
    rows = run(exe, ["setup", "new synhelp", "in 0 0 ramp -1 0.03", "dsp 0", "tick 0 3 all"])
    outs = {}
    for row in rows:
        if row[0] == "out":
            outs.setdefault(int(row[2]), []).extend(floats(row))
    keys = sorted(outs)
    ok = len(keys) == 4
    if ok:
        zero, copy, plus, scalar = (outs[k] for k in keys)
        # the driver prints 9 significant digits: twice a printed value is within one unit of the last of them
        ok = (len(copy) == 192 and any(copy) and zero == [0.0] * 192 and len(plus) == 192
              and all(abs(p - 2 * v) <= 1e-8 * max(1.0, abs(p)) * 10 for p, v in zip(plus, copy)) and scalar == [0.25] * 192)
    check("dsp_add_zero / copy / plus / scalarcopy outputs: zero, the input, twice it, the scalar", ok, sorted(outs))


def test_byo_loop():
    """Pd's own loop~ wraps its class in `#ifdef PD`: the generator compiles with -DPD as Pd's build does, so the
    bring-your-own path describes it (crates/pdlang-control/testdata/extpath/byo/loop~.desc), as the built-in descriptor but for its
    `library` line."""
    path = os.path.join(g.EXT, "src", "pd", "loop~.c")
    want = open(os.path.join(ROOT, "crates", "pdlang-control", "testdata", "extpath", "byo", "loop~.desc")).read()
    r = gen_text("loop~", ["--class", "loop~", "--setup", "loop_tilde_setup", "--src", path])
    check("--class loop~ (Pd's extra/loop~, its body under #ifdef PD) gives the committed test descriptor byte for byte",
          r.returncode == 0 and r.stdout == want, r.stdout[-400:])
    built_in = open(os.path.join(g.POOL_DIR, "loop~.desc")).read()
    drop = lambda t: [l for l in t.splitlines() if not l.startswith("library")]
    check("the bring-your-own loop~ descriptor is the built-in one but for its library line",
          drop(want) == drop(built_in) and want != built_in, want)


def test_byo_gain():
    """The test external of the --ext-path rows (crates/pdlang-control/testdata/extpath/src/byogain~.c) gives the descriptor they
    load, crates/pdlang-control/testdata/extpath/descriptors/byogain~.desc, byte for byte."""
    path = os.path.join(ROOT, "crates", "pdlang-control", "testdata", "extpath", "src", "byogain~.c")
    want = open(os.path.join(ROOT, "crates", "pdlang-control", "testdata", "extpath", "descriptors", "byogain~.desc")).read()
    r = gen_text("byogain~", ["--class", "byogain~", "--setup", "byogain_tilde_setup", "--src", path])
    check("--class byogain~ gives the committed --ext-path descriptor byte for byte",
          r.returncode == 0 and r.stdout == want, r.stdout[-400:])


def test_args_dash():
    """An --args vector that starts with a dash (a flag argument, `-hop 64`) is read as given, as a separate word
    and in the `--args=` form alike."""
    check("args_joined joins each --args pair and keeps every other word",
          g.args_joined(["--class", "c", "--args", "-hop 64", "--args", "", "--args=-x", "--args"])
          == ["--class", "c", "--args=-hop 64", "--args=", "--args=-x", "--args"])
    path = os.path.join(ROOT, "crates", "pdlang-control", "testdata", "extpath", "src", "byogain~.c")
    base = ["--class", "byogain~", "--setup", "byogain_tilde_setup", "--src", path]
    r = gen_text("args-dash", base + ["--args", "-hop 64"])
    r2 = gen_text("args-dash-eq", base + ["--args=-hop 64"])
    check("--args '-hop 64' is accepted and describes the class as --args=-hop 64 does",
          r.returncode == 0 and r2.returncode == 0 and r.stdout == r2.stdout, r.stdout[-400:])


MANIFEST_HEAD = "# a test library of two core classes\nlibrary  pd-extra\ncommit   f009fd8d\ninclude  %s\nlib      pdlang_test\n\n"


def test_manifest():
    """`--manifest` (an externals library kept outside the tree, as the pdlang-cyclone repo's manifest.txt): a manifest of
    two core classes, one with a heap cap and several vectors, gives their committed descriptors byte for byte and passes
    --check; a malformed manifest is refused naming its line."""
    d = os.path.join(work_dir(), "manifest")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    text = (MANIFEST_HEAD % pd
            + "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | 0 ; 3 ; -5\n" % pd
            + "choice | choice_setup | %s/choice.c | extra/choice/choice.c | BSD-3 + MSP permission notice | control | 16384 | "
              "0 ; 1\n" % pd)
    path = os.path.join(d, "manifest.txt")
    with open(path, "w") as f:
        f.write(text)
    head, rows = g.read_manifest(path)
    check("read_manifest: the header and the rows in the file's order", list(rows) == ["lrshift~", "choice"]
          and head["include"] == [pd] and head["lib"] == "pdlang_test"
          and rows["choice"]["vectors"] == ["0", "1"] and rows["choice"]["heap_msg"] == 16384
          and rows["lrshift~"]["kind"] == "signal", (head, rows))
    out = os.path.join(d, "out")
    r = gen_text("manifest", ["--manifest", path, "--out", out])
    for name in ("lrshift~", "choice"):
        a = open(os.path.join(out, name + ".desc")).read() if os.path.exists(os.path.join(out, name + ".desc")) else None
        check("--manifest writes %s.desc byte for byte as the committed one" % name,
              r.returncode == 0 and a == open(os.path.join(g.POOL_DIR, name + ".desc")).read(), r.stdout[-400:])
    r = gen_text("manifest-check", ["--check", "--manifest", path, "--desc-dir", out])
    check("--check --manifest creates the manifest's classes in libpd with their lets", r.returncode == 0
          and "check lrshift~: inlets s outlets s ok" in r.stdout and "check choice: inlets c outlets c ok" in r.stdout, r.stdout)
    r = gen_text("manifest-out", ["--manifest", path])
    check("--manifest without --out is refused (the committed descriptors are --all's)", r.returncode == 2
          and "--manifest needs --out" in r.stdout, r.stdout)
    for what, row, want in (("a row of seven columns", "avg~ | avg_tilde_setup | a.c | u | BSD-3 | mixed | 0", "has 7 columns"),
                            ("an unknown kind", "avg~ | avg_tilde_setup | a.c | u | BSD-3 | unit | 0 | -", "kind `unit`"),
                            ("a row without vectors", "avg~ | avg_tilde_setup | a.c | u | BSD-3 | mixed | 0 | ", "the vectors")):
        bad = os.path.join(d, "bad.txt")
        with open(bad, "w") as f:
            f.write(MANIFEST_HEAD % "inc" + row + "\n")
        r = gen_text("manifest-bad", ["--manifest", bad, "--out", out])
        check("--manifest refuses %s, naming its line" % what, r.returncode == 1 and "bad.txt:7:" in r.stdout and want in r.stdout,
              r.stdout)


def test_shared_source():
    """One source making two classes, each by a setup of its own (a library's second name of a class, as ELSE's
    car2pol~.c makes `car2pol~` and `cartopol~`): two manifest rows naming that source are described, pass --check (the
    source linked into libpd once), and `externals/build.sh --classes` puts its object into the library once."""
    d = os.path.join(work_dir(), "shared_source")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "src"))
    with open(os.path.join(d, "src", "syntwo.c"), "w") as f:
        f.write('#include "m_pd.h"\nstatic t_class *syntwo_class;\ntypedef struct _syntwo { t_object x_obj; } t_syntwo;\n'
                'static void syntwo_float(t_syntwo *x, t_floatarg v) { outlet_float(x->x_obj.ob_outlet, v); }\n'
                'static void *syntwo_new(void) { t_syntwo *x = (t_syntwo *)pd_new(syntwo_class); outlet_new(&x->x_obj, &s_float);\n'
                '  return x; }\n'
                'static void mk(const char *name) { syntwo_class = class_new(gensym(name), (t_newmethod)syntwo_new, 0,\n'
                '  sizeof(t_syntwo), 0, 0); class_addfloat(syntwo_class, syntwo_float); }\n'
                'void syntwo_setup(void) { mk("syntwo"); }\nvoid syntwo2_setup(void) { mk("syntwo2"); }\n')
    man = os.path.join(d, "manifest.txt")
    with open(man, "w") as f:
        f.write(MANIFEST_HEAD % "src" + "syntwo  | syntwo_setup  | src/syntwo.c | syntwo.c | BSD-3 | control | 0 | -\n"
                "syntwo2 | syntwo2_setup | src/syntwo.c | syntwo.c | BSD-3 | control | 0 | -\n")
    out = os.path.join(d, "desc")
    r = gen_text("shared-gen", ["--manifest", man, "--out", out])
    check("two classes of one source are both described", r.returncode == 0 and sorted(os.listdir(out)) == ["syntwo.desc", "syntwo2.desc"],
          r.stdout)
    r = gen_text("shared-check", ["--check", "--manifest", man, "--desc-dir", out])
    check("--check of two classes of one source links it into libpd once", r.returncode == 0 and
          "check syntwo: inlets c outlets c ok" in r.stdout and "check syntwo2: inlets c outlets c ok" in r.stdout, r.stdout)
    classes = os.path.join(d, "classes.in")
    with open(classes, "w") as f:
        f.write("syntwo:src/syntwo.c syntwo2:src/syntwo.c\n")
    lib = os.path.join(d, "lib")
    r = g.sh(["sh", os.path.join(g.EXT, "build.sh"), "native", lib, "--classes", classes, "--src", d, "--lib", "pdlang_two"])
    members = g.sh(["ar", "t", os.path.join(lib, "libpdlang_two.a")]).stdout.split()
    check("build.sh --classes: two classes of one source, its object once in the library", r.returncode == 0 and
          members == ["src_syntwo.o"] and "2 of 2 classes built" in r.stdout, (r.stdout, members))


SYNHELP_H = "float synhelp_ok(float v);\nint synhelp_bad(void);\nint synhelp_seed(int ac);\nvoid synhelp_init(void);\nextern float *synhelp_tab;\n"
# A shared source of helpers (a manifest's `shared` line, as ELSE's Source/Shared/random.c and buffer.c): a pure
# function, one that calls getenv (no runtime symbol), one that reads the wall clock as random.c's get_seed does, and a
# table made once by a class setup and cached in a static, as buffer.c's init_sine_table.
SYNHELP_C = ('#include <stdlib.h>\n#include <time.h>\n#include "m_pd.h"\n#include "synhelp.h"\n'
             'float *synhelp_tab;\nfloat synhelp_ok(float v) { return 2 * v + synhelp_tab[3]; }\n'
             'int synhelp_bad(void) { return getenv("HOME") != 0; }\n'
             'int synhelp_seed(int ac) { return ac ? ac : (int)time(NULL); }\n'
             'void synhelp_init(void) { int i; if (synhelp_tab) return; synhelp_tab = (float *)getbytes(4096 * sizeof(float));\n'
             '  for (i = 0; i < 4096; i++) synhelp_tab[i] = i; }\n')
SYNUSE_C = ('#include "m_pd.h"\n#include "synhelp.h"\nstatic t_class *%(n)s_class;\ntypedef struct { t_object x_obj; int seed; } t_%(n)s;\n'
            'static void %(n)s_float(t_%(n)s *x, t_floatarg v) { outlet_float(x->x_obj.ob_outlet, %(call)s); }\n'
            'static void *%(n)s_new(void) { t_%(n)s *x = (t_%(n)s *)pd_new(%(n)s_class); x->seed = synhelp_seed(0);\n'
            '  outlet_new(&x->x_obj, &s_float); return x; }\n'
            'void %(n)s_setup(void) { %(n)s_class = class_new(gensym("%(n)s"), (t_newmethod)%(n)s_new, 0, sizeof(t_%(n)s), 0, 0);\n'
            '  class_addfloat(%(n)s_class, %(n)s_float); synhelp_init(); }\n')


def test_needs():
    """A manifest's `needs` line: a class reading the shared table that only another class's setup makes (synhelp_init,
    as ELSE's `xmod~` reads buffer.c's sine table) is refused without the line (the probe reads a null table), and
    described with it, the table made before its setup, its descriptor's format 8 `needs` line naming the function and
    the class whose code reaches it; with no such class the line is refused; a malformed `needs` line and one naming no
    class row are refused naming the line."""
    d = os.path.join(work_dir(), "needs")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "src"))
    need = (SYNUSE_C % dict(n="synneed", call="synhelp_ok(v)")).replace(" synhelp_init(); }", " }")
    for name, text in (("synhelp.h", SYNHELP_H), ("synhelp.c", SYNHELP_C), ("synneed.c", need),
                       ("synuse.c", SYNUSE_C % dict(n="synuse", call="synhelp_ok(v)"))):
        with open(os.path.join(d, "src", name), "w") as f:
            f.write(text)
    rows = ("synneed | synneed_setup | src/synneed.c | synneed.c | BSD-3 | control | 0 | -\n"
            "synuse | synuse_setup | src/synuse.c | synuse.c | BSD-3 | control | 0 | -\n")

    def gen(tag, extra, body=rows):
        man = os.path.join(d, tag + ".txt")
        with open(man, "w") as f:
            f.write(MANIFEST_HEAD % "src" + "shared   src/synhelp.c\n" + extra + body)
        out = os.path.join(d, tag)
        r = gen_text("needs-" + tag, ["--manifest", man, "--out", out])
        p = os.path.join(out, "synneed.desc")
        return r, open(p).read() if os.path.exists(p) else ""

    r, desc = gen("without", "")
    check("a class reading a table no setup of its own makes is refused without a `needs` line",
          r.returncode == 1 and "externals: synneed: refused" in r.stdout and not desc, r.stdout[-400:])
    r, desc = gen("with", "needs    synneed synhelp_init\n")
    check("with `needs synneed synhelp_init` the class is described, format 8, the line naming the function and synuse",
          r.returncode == 0 and desc.startswith("format             8\n")
          and re.search(r"^needs +synhelp_init synuse$", desc, re.M) is not None, (r.stdout[-400:], desc))
    r, desc = gen("nomaker", "needs    synneed synhelp_init\n", rows.splitlines(True)[0])
    check("a `needs` line no other class's code answers is refused naming the function",
          r.returncode == 1 and "synneed: refused: `needs`: no other class of the library reaches `synhelp_init`" in r.stdout,
          r.stdout[-400:])
    for tag, line, want in (("bad", "needs    synneed\n", "want `needs <class> <function>`"),
                            ("noclass", "needs    nosuch synhelp_init\n", "`needs nosuch` names no class row")):
        r, _ = gen(tag, line)
        check("a `needs` line %s is refused" % ("of one word" if tag == "bad" else "naming no class row"),
              r.returncode == 1 and want in r.stdout, r.stdout[-400:])


def test_shared_helpers():
    """A manifest's `shared` source: a class calling a helper that needs only runtime and libc symbols is described (its
    setup's cached table out of heap_ctor: the setup pool; the wall clock read as 0), passes --check with the source
    linked into libpd, and its float out is 2v + table[3]; a class calling a helper that calls getenv is refused naming
    getenv, though both classes link the same source; `externals/build.sh --classes --shared` puts the source into the
    library once."""
    d = os.path.join(work_dir(), "shared_helpers")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "src"))
    for name, text in (("synhelp.h", SYNHELP_H), ("synhelp.c", SYNHELP_C),
                       ("synuse.c", SYNUSE_C % dict(n="synuse", call="synhelp_ok(v)")),
                       ("synbad.c", SYNUSE_C % dict(n="synbad", call="synhelp_bad() + v"))):
        with open(os.path.join(d, "src", name), "w") as f:
            f.write(text)
    man =os.path.join(d, "manifest.txt")
    with open(man, "w") as f:
        f.write(MANIFEST_HEAD % "src" + "shared   src/synhelp.c\n"
                "synuse | synuse_setup | src/synuse.c | synuse.c | BSD-3 | control | 0 | -\n"
                "synbad | synbad_setup | src/synbad.c | synbad.c | BSD-3 | control | 0 | -\n")
    head, rows = g.read_manifest(man)
    check("read_manifest: a `shared` line is a source relative to the manifest", head["shared"] == [os.path.join(d, "src", "synhelp.c")],
          head)
    out = os.path.join(d, "desc")
    r = gen_text("helpers-gen", ["--manifest", man, "--out", out])
    desc = open(os.path.join(out, "synuse.desc")).read() if os.path.exists(os.path.join(out, "synuse.desc")) else ""
    check("a class calling a shared helper is described, its setup's table not in heap_ctor (the setup pool)",
          re.search(r"^heap_ctor +const 0$", desc, re.M) is not None, r.stdout)
    check("a class whose shared helper calls getenv is refused naming getenv, not the source's other helpers",
          r.returncode == 1 and "externals: synbad: refused: calls getenv" in r.stdout and "synuse: refused" not in r.stdout, r.stdout)
    r = gen_text("helpers-check", ["--check", "--manifest", man, "--desc-dir", out])
    check("--check links the shared source into libpd", r.returncode == 0 and "check synuse: inlets c outlets c ok" in r.stdout, r.stdout)
    w = work_dir()
    runtime = extrt_obj()
    shared = g.build_shared(head["shared"], [os.path.join(d, "src")], w)
    exe = g.build_class("synuse", "synuse_setup", os.path.join(d, "src", "synuse.c"), [os.path.join(d, "src")], w, runtime, shared)
    rows_out = g.run_script(exe, ["reset 48000 64 0", "setup", "new synuse", "msg 0 0 float 5"])
    emits = [float(r[5]) for r in rows_out if r[0] == "emit"]
    check("synuse's float out is 2v + the setup table's value (13 for 5)", emits == [13.0], rows_out)
    classes = os.path.join(d, "classes.in")
    with open(classes, "w") as f:
        f.write("synuse:src/synuse.c\n")
    lib = os.path.join(d, "lib")
    r = g.sh(["sh", os.path.join(g.EXT, "build.sh"), "native", lib, "--classes", classes, "--src", d, "--inc", os.path.join(d, "src"),
              "--shared", "src/synhelp.c", "--lib", "pdlang_help"])
    members = g.sh(["ar", "t", os.path.join(lib, "libpdlang_help.a")]).stdout.split()
    check("build.sh --classes --shared: the shared source's object once in the library", r.returncode == 0 and
          members == ["src_synuse.o", "shared_src_synhelp.o"] and "ok shared src/synhelp.c" in open(os.path.join(lib, "classes.txt")).read(),
          (r.stdout, members))


def test_count_rule_and_loadbang_probe():
    """A heap that grows with the number of creation atoms is `count * c [+ d]`; an argument's own rule comes first; the
    `loadbang` method is probed with LB_LOAD, as the compiled patch calls it."""
    check("fit_rule: 16 bytes per creation atom is count * 16",
          g.fit_rule([0, 16, 32], ["", "5", "1 2"]) == "count * 16", g.fit_rule([0, 16, 32], ["", "5", "1 2"]))
    check("fit_rule: count * c + d", g.fit_rule([8, 24, 40], ["", "5", "1 2"]) == "count * 16 + 8",
          g.fit_rule([8, 24, 40], ["", "5", "1 2"]))
    check("fit_rule: an argument's rule before the count's", g.fit_rule([4, 8], ["1", "2"]) == "arg0 * 4",
          g.fit_rule([4, 8], ["1", "2"]))
    check("fit_rule: no rule for a heap that fits neither", g.fit_rule([0, 16, 32], ["", "2", "3"]) is None,
          g.fit_rule([0, 16, 32], ["", "2", "3"]))
    check("send_probes: loadbang(F) is probed with `loadbang 0`, sent to the object itself",
          g.send_probes("loadbang(F)", ["c"]) == [(None, "loadbang 0", "short")], g.send_probes("loadbang(F)", ["c"]))
    check("probe_line: a probe to the object itself is a `call` line, one into an inlet a `msg` line",
          (g.probe_line(2, None, "loadbang 0"), g.probe_line(2, 1, "float 3")) == ("call 2 loadbang 0", "msg 2 1 float 3"),
          (g.probe_line(2, None, "loadbang 0"), g.probe_line(2, 1, "float 3")))
    check("fit_rule: two equal first values still fit argI", g.fit_rule([4, 4, 8], ["1", "1", "2"]) == "arg0 * 4",
          g.fit_rule([4, 4, 8], ["1", "1", "2"]))


def test_close_sends():
    """The `close_sends` line: a class whose `loadbang` method sends when Pd calls it with LB_CLOSE (ELSE's closebang) has
    the line, in the `sends` form, and the descriptor is format 6; one whose method sends only for LB_LOAD has neither."""
    template = ('#include "m_pd.h"\nstatic t_class *STEM_class;\ntypedef struct _STEM { t_object x_obj; } t_STEM;\n'
                'static void *STEM_new(void) { t_STEM *x = (t_STEM *)pd_new(STEM_class); outlet_new(&x->x_obj, &s_bang); '
                'return x; }\n'
                'static void STEM_loadbang(t_STEM *x, t_floatarg f) { if ((int)f == WHEN) outlet_bang(x->x_obj.ob_outlet); }\n'
                'void STEM_setup(void) { STEM_class = class_new(gensym("STEM"), (t_newmethod)STEM_new, 0, sizeof(t_STEM), '
                'CLASS_NOINLET, 0); class_addmethod(STEM_class, (t_method)STEM_loadbang, gensym("loadbang"), A_DEFFLOAT, 0); }\n')
    for stem, when, want in (("synclose", "2", "loadbang=0:1"), ("synload", "0", None)):
        path = os.path.join(work_dir(), stem + ".c")
        with open(path, "w") as f:
            f.write(template.replace("STEM", stem).replace("WHEN", when))
        r = gen_text(stem, ["--class", stem, "--setup", stem + "_setup", "--src", path])
        lines = r.stdout.splitlines()
        if want:
            # the driver's `call` reaches the method of a class with no inlet, which takes no message into an inlet 0
            rows = run(driver(stem, stem + "_setup", path), ["setup", "new " + stem, "msg 0 0 loadbang 2",
                                                            "call 0 loadbang 2", "call 0 nosuch", "call 0 loadbang 0"])
            got = [x[:2] if x[0] != "emit" else [x[0], x[2], x[4]] for x in rows if x[0] != "post"]
            check("driver `call`: a CLASS_NOINLET class's `loadbang` runs (one bang for LB_CLOSE), a `msg` into its inlet 0 "
                  "and a selector it lacks fail",
                  got == [["new", "inst=0"], ["msg", "failed"], ["emit", "0", "bang"], ["call", "ok"],
                          ["call", "failed"], ["call", "ok"]], rows)
            check("close_sends: a loadbang method that sends for LB_CLOSE has `close_sends %s`, format 6" % want,
                  r.returncode == 0 and "%-19s%s" % ("close_sends", want) in lines and "%-19s6" % "format" in lines
                  and "%-19sloadbang=none" % "sends" in lines, r.stdout)
        else:
            check("close_sends: a loadbang method that sends only for LB_LOAD has no `close_sends` line and no `format` line",
                  r.returncode == 0 and "%-19sloadbang=0:1" % "sends" in lines
                  and not any(ln.split()[0] in ("close_sends", "format") for ln in lines if ln.split()), r.stdout)
    check("close_sends: no `loadbang` method, no measurement", g.measure_close_sends(None, "x", [""], ["bang", "float(f)"]) is None)


def test_symbol_vectors():
    """A vector may hold symbol atoms (`pluck~ -in`, `initmess -2.5 foo`): a symbol position takes no `argI` rule, and the
    count rules count it as an argument."""
    for values, vectors, want in (([16, 32, 16], ["5", "1 2", "-in"], "count * 16"),
                                  ([4, 8], ["1 foo", "2 foo"], "arg0 * 4"),
                                  ([16, 32], ["-in", "-in 2"], "count * 16"),
                                  ([8, 16], ["-2.5 foo", "1 2"], None)):
        got = g.fit_rule(values, vectors)
        check("fit_rule %s over %s: %s" % (values, vectors, want), got == want, got)
    for counts, vectors, want in (([5, 6], ["-in", "-in 2"], "count(args) + 4"),
                                  ([3, 4], ["2 foo", "3 foo"], "arg0 + 1"),
                                  ([2, 3, 2], ["2", "3", "-init"], None)):
        got = g.fit_count(counts, vectors)
        check("fit_count %s over %s: %s" % (counts, vectors, want), got == want, got)


def test_repeated_message():
    """A method's first probe is sent twice in a row, and a bang outlet (`outlet_new(.., &s_bang)`) is described by what it
    sends: on a synthetic class written here that sends a message out of its bang outlet when it is the last one again, as
    ELSE's `changed` does, that outlet is `c:anything` and its `sends` entry is there."""
    probes = g.send_probes("anything", ["c"])
    check("send_probes: an `anything` method's first list is sent twice in a row, the other probes once",
          probes == [(0, "anything 1 2 3", "short")] * 2 + [(0, "anything 1 2 3 4 5 6 7 8 9", "long"), (0, "anything", "short")],
          probes)
    check("send_probes: a bang is sent twice, not three times", g.send_probes("bang", ["c"]) == [(0, "bang", "short")] * 2,
          g.send_probes("bang", ["c"]))
    path = os.path.join(work_dir(), "synrep.c")
    with open(path, "w") as f:
        f.write('#include "m_pd.h"\nstatic t_class *synrep_class;\n'
                'typedef struct _synrep { t_object x_obj; t_outlet *x_same; t_symbol *x_s; int x_n; t_float x_f; } t_synrep;\n'
                'static void *synrep_new(void) { t_synrep *x = (t_synrep *)pd_new(synrep_class); outlet_new(&x->x_obj, &s_anything); '
                'x->x_same = outlet_new(&x->x_obj, &s_bang); x->x_s = 0; x->x_n = -1; x->x_f = 0; return x; }\n'
                'static void synrep_anything(t_synrep *x, t_symbol *s, int n, t_atom *a) { t_float f = n ? atom_getfloat(a) : 0; '
                'if (s == x->x_s && n == x->x_n && f == x->x_f) outlet_anything(x->x_same, s, n, a); '
                'else outlet_anything(x->x_obj.ob_outlet, s, n, a); x->x_s = s; x->x_n = n; x->x_f = f; }\n'
                'void synrep_setup(void) { synrep_class = class_new(gensym("synrep"), (t_newmethod)synrep_new, 0, sizeof(t_synrep), 0, 0); '
                'class_addanything(synrep_class, synrep_anything); }\n')
    r = gen_text("synrep", ["--class", "synrep", "--setup", "synrep_setup", "--src", path])
    for want in ("outlets            c:list1 c:anything\n", "sends              anything=0:1,1:1\n"):
        check("bang outlets: synrep's %s" % want.split()[0], r.returncode == 0 and want in r.stdout, r.stdout)


# A synthetic class shaped as ELSE's ffdelay~: its output has one channel per float creation atom, or per atom of its last
# `time` message, unless a signal reaches its inlet 1 (the runtime's connection traverser, as ELSE's magic.c walks it).
SYNMC = r'''#include "m_pd.h"
#include "g_canvas.h"
static t_class *synmc_class;
typedef struct _synmc { t_object x_obj; t_float x_f; int x_n; } t_synmc;
static int synmc_sig2(t_synmc *x)
{
    t_linetraverser t;
    linetraverser_start(&t, 0);
    while (linetraverser_next(&t)) if (t.tr_ob2 == &x->x_obj && t.tr_inno == 1) return 1;
    return 0;
}
static t_int *synmc_perform(t_int *w)
{
    t_sample *in = (t_sample *)w[1], *out = (t_sample *)w[2];
    int n = (int)w[3];
    while (n--) *out++ = *in++;
    return w + 4;
}
static void synmc_dsp(t_synmc *x, t_signal **sp)
{
    signal_setmultiout(&sp[2], synmc_sig2(x) ? 1 : x->x_n);
    dsp_add(synmc_perform, 3, sp[0]->s_vec, sp[2]->s_vec, (t_int)sp[0]->s_length);
}
static void synmc_time(t_synmc *x, t_symbol *s, int ac, t_atom *av)
{
    (void)s; (void)av;
    if (ac && ac != x->x_n) { x->x_n = ac; canvas_update_dsp(); }
}
static void synmc_set(t_synmc *x, t_symbol *s, int ac, t_atom *av) { (void)x; (void)s; (void)ac; (void)av; }
static void *synmc_new(t_symbol *s, int ac, t_atom *av)
{
    t_synmc *x = (t_synmc *)pd_new(synmc_class);
    int i, n = 0;
    (void)s;
    for (i = 0; i < ac; i++) if (av[i].a_type == A_FLOAT) n++;
    x->x_n = n ? n : 1;
    x->x_f = 0;
    inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    outlet_new(&x->x_obj, &s_signal);
    return x;
}
void synmc_tilde_setup(void)
{
    synmc_class = class_new(gensym("synmc~"), (t_newmethod)synmc_new, 0, sizeof(t_synmc), 0, A_GIMME, 0);
    CLASS_MAINSIGNALIN(synmc_class, t_synmc, x_f);
    class_addmethod(synmc_class, (t_method)synmc_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(synmc_class, (t_method)synmc_time, gensym("time"), A_GIMME, 0);
    class_addmethod(synmc_class, (t_method)synmc_set, gensym("set"), A_GIMME, 0);
}
'''

# A synthetic class shaped as ELSE's brown~ and repeat~: its output has as many channels as the value of its creation
# atom or of its last `ch` message's atom, truncated, at least one, unless a signal reaches its inlet.
SYNCH = r'''#include "m_pd.h"
#include "g_canvas.h"
static t_class *synch_class;
typedef struct _synch { t_object x_obj; t_float x_f; int x_n; } t_synch;
static int synch_sig(t_synch *x)
{
    t_linetraverser t;
    linetraverser_start(&t, 0);
    while (linetraverser_next(&t)) if (t.tr_ob2 == &x->x_obj && t.tr_inno == 0) return 1;
    return 0;
}
static t_int *synch_perform(t_int *w)
{
    t_sample *out = (t_sample *)w[1];
    int n = (int)w[2];
    while (n--) *out++ = 0;
    return w + 3;
}
static void synch_dsp(t_synch *x, t_signal **sp)
{
    signal_setmultiout(&sp[1], synch_sig(x) ? 1 : x->x_n);
    dsp_add(synch_perform, 2, sp[1]->s_vec, (t_int)sp[1]->s_length);
}
static void synch_ch(t_synch *x, t_floatarg f)
{
    x->x_n = f < 1 ? 1 : (int)f;
    canvas_update_dsp();
}
static void synch_gain(t_synch *x, t_floatarg f) { (void)x; (void)f; }
static void *synch_new(t_floatarg f)
{
    t_synch *x = (t_synch *)pd_new(synch_class);
    x->x_n = f < 1 ? 1 : (int)f;
    x->x_f = 0;
    outlet_new(&x->x_obj, &s_signal);
    return x;
}
void synch_tilde_setup(void)
{
    synch_class = class_new(gensym("synch~"), (t_newmethod)synch_new, 0, sizeof(t_synch), 0, A_DEFFLOAT, 0);
    CLASS_MAINSIGNALIN(synch_class, t_synch, x_f);
    class_addmethod(synch_class, (t_method)synch_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(synch_class, (t_method)synch_ch, gensym("ch"), A_FLOAT, 0);
    class_addmethod(synch_class, (t_method)synch_gain, gensym("gain"), A_FLOAT, 0);
}
'''


def test_multiout():
    """`--multiout` (a manifest's `multiout` line) probes the shapes Pd makes multichannel: on the synthetic class above the
    descriptor's `multiout` line is `unconnected=1 args=1 m:time=1` (pdlang's ext.rs `MultiOut` reads it), its other
    lines as without the flag; on synch~, whose channel count is a value, it is `vunconnected=0 arg0=1 v:ch=1`; a class
    the probes show no such shape is refused; the manifest's `multiout` names a class of its rows; `atoms_threshold` and
    `value_threshold` read the channel counts."""
    path = os.path.join(work_dir(), "synmc.c")
    with open(path, "w") as f:
        f.write(SYNMC)
    args = ["--class", "synmc~", "--setup", "synmc_tilde_setup", "--src", path]
    plain = gen_text("synmc", args)
    r = gen_text("synmc-multiout", args + ["--multiout"])
    check("--multiout: synmc~'s `multiout` line, after its other lines", r.returncode == 0 and plain.returncode == 0
          and r.stdout == plain.stdout + "multiout           unconnected=1 args=1 m:time=1\n", r.stdout + plain.stdout)
    r = gen_text("lrshift-multiout", ["--class", "lrshift~", "--setup", "lrshift_tilde_setup", "--src",
                                      src("src/pd/lrshift~.c"), "--multiout"])
    check("--multiout: a class no probe makes multichannel is refused", r.returncode == 1
          and "no creation atoms or method message of up to 3 floats or of one value up to 4 makes its output multichannel"
          in r.stdout, r.stdout)
    path = os.path.join(work_dir(), "synch.c")
    with open(path, "w") as f:
        f.write(SYNCH)
    args = ["--class", "synch~", "--setup", "synch_tilde_setup", "--src", path]
    plain = gen_text("synch", args)
    r = gen_text("synch-multiout", args + ["--multiout"])
    check("--multiout: synch~'s value entries, a creation atom's and the `ch` method's", r.returncode == 0
          and plain.returncode == 0 and r.stdout == plain.stdout + "multiout           vunconnected=0 arg0=1 v:ch=1\n",
          r.stdout + plain.stdout)
    for counts, want in (([1, 2, 3, 4], 1), ([1, 1, 3, 4], 2), ([1, None, 3, 4], 1), ([1, 1, 1, 1], None),
                         ([2, 2, 3, 4], None), ([None, 2, 3, 4], None)):
        got = g.value_threshold(counts, "t")
        check("value_threshold %s is %s" % (counts, want), got == want, got)
    try:
        got = g.value_threshold([1, 2, 1, 4], "t")
    except g.Refused as e:
        got = str(e)
    check("value_threshold [1, 2, 1, 4] is refused", "not one channel up to a value" in str(got), got)
    for counts, want in (([1, 1, 2, 3], 1), ([1, None, 2, 3], 0), ([1, 1, 1, 1], None)):
        got = g.atoms_threshold(counts, "t")
        check("atoms_threshold %s is %s" % (counts, want), got == want, got)
    for counts in ([2, 2, 3, 4], [1, 2, 1]):
        try:
            got = g.atoms_threshold(counts, "t")
        except g.Refused as e:
            got = str(e)
        check("atoms_threshold %s is refused" % counts, "not one channel up to a number of atoms" in str(got), got)
    d = os.path.join(work_dir(), "manifest-mc")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "multiout lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `multiout` line lists its class", head["multiout"] == ["lrshift~"], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "multiout nosuch~\n" + row)
    r = gen_text("manifest-mc-bad", ["--manifest", p, "--out", os.path.join(d, "out")])
    check("read_manifest: a `multiout` line naming no class row is refused", r.returncode == 1
          and "`multiout nosuch~` names no class row" in r.stdout, r.stdout)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "tables lrshift~ ch\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `tables <class> ch` line lists its class in `tables` and `tables-ch`",
          head["tables"] == ["lrshift~"] and head["tables-ch"] == ["lrshift~"], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "tables lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `tables <class>` line lists its class in `tables` alone",
          head["tables"] == ["lrshift~"] and head["tables-ch"] == [], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "tables lrshift~ chan\n" + row)
    r = gen_text("manifest-tables-bad", ["--manifest", p, "--out", os.path.join(d, "out")])
    check("read_manifest: a `tables` line with another word than `ch` or `method <selector>` is refused", r.returncode == 1
          and "want `tables <class>`, `tables <class> ch` or `tables <class> method <selector>`" in r.stdout, r.stdout)


# A synthetic class shaped as ELSE's spread~: its signal inlets are the value of its creation atom 0, at least two, its
# signal outlets the value of atom 1, at least one; atom 2 sets nothing.
SYNLV = r'''#include "m_pd.h"
static t_class *synlv_class;
typedef struct _synlv { t_object x_obj; t_float x_f; int x_outs; } t_synlv;
static t_int *synlv_perform(t_int *w)
{
    return w + 1;
}
static void synlv_dsp(t_synlv *x, t_signal **sp)
{
    (void)x; (void)sp;
    dsp_add(synlv_perform, 0);
}
static void *synlv_new(t_symbol *s, int ac, t_atom *av)
{
    t_synlv *x = (t_synlv *)pd_new(synlv_class);
    int i, ins = ac > 0 ? (int)atom_getfloat(av) : 2, outs = ac > 1 ? (int)atom_getfloat(av + 1) : 1;
    (void)s;
    ins = ins < 2 ? 2 : ins;
    outs = outs < 1 ? 1 : outs;
    x->x_f = 0;
    for (i = 1; i < ins; i++) inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    for (i = 0; i < outs; i++) outlet_new(&x->x_obj, &s_signal);
    return x;
}
void synlv_tilde_setup(void)
{
    synlv_class = class_new(gensym("synlv~"), (t_newmethod)synlv_new, 0, sizeof(t_synlv), 0, A_GIMME, 0);
    CLASS_MAINSIGNALIN(synlv_class, t_synlv, x_f);
    class_addmethod(synlv_class, (t_method)synlv_dsp, gensym("dsp"), A_CANT, 0);
}
'''


def test_letvalues():
    """`--letvalues` (a manifest's `letvalues` line) probes the creation values that give a class its `inlets` /
    `outlets` lines' lets: on the synthetic class above, which truncates its values, the descriptor's `letvalues` line
    is `arg0=<3 arg1=<2` (pdlang's ext.rs `LetValues` reads it), its other lines as without the flag; a class whose
    lets no value sets is refused; the manifest's `letvalues` names a class of its rows. The grid's pieces and ranges
    on lets functions of a value: a truncating and a float-comparing step, two ranges, a last integer in the range, and
    the refusal of a step the grid cannot place."""
    trunc = lambda lo: (lambda v: max(lo, int(v)))
    ceil = lambda lo: (lambda v: max(lo, math.ceil(v)))
    for f, base, want in ((trunc(1), 1, "<2"), (trunc(2), 2, "<3"), (ceil(2), 2, "<=2"),
                          (lambda v: 1 if int(v) == 1 else 2, 2, "<1,2..<=8"),
                          (lambda v: max(1, int(v)), 2, "2..<3"), (lambda v: max(1, math.ceil(v)), 3, "2<..<=3"),
                          (lambda v: 0 if v == 8 else 1, 0, "8")):
        try:
            got = g.letvalue_ranges(g.letvalue_pieces(f, "atom 0's values"), base)
        except g.Refused as e:
            got = str(e)
        check("letvalue_ranges: %s" % want, got == want, got)
    for f, what in ((lambda v: int(2 * v), "atom 0's values -100 and -2.00390625 differ"),
                    (lambda v: int(2 * v) if v > -1 else 0, "atom 0's values -0.99609375 and -0.00390625 differ"),
                    (lambda v: 0 if v == 4 else (1 if v < 4 else 2), "atom 0's values 4 are neither")):
        try:
            got = g.letvalue_pieces(f, "atom 0's values")
        except g.Refused as e:
            got = str(e)
        check("letvalue_pieces refuses: %s" % what, what in str(got), got)
    path = os.path.join(work_dir(), "synlv.c")
    with open(path, "w") as f:
        f.write(SYNLV)
    args = ["--class", "synlv~", "--setup", "synlv_tilde_setup", "--src", path]
    plain = gen_text("synlv", args)
    r = gen_text("synlv-letvalues", args + ["--letvalues"])
    check("--letvalues: synlv~'s `letvalues` line, after its other lines", r.returncode == 0 and plain.returncode == 0
          and "inlets             s s\n" in plain.stdout and "variadic           none\n" in plain.stdout
          and r.stdout == plain.stdout + "letvalues          arg0=<3 arg1=<2\n", r.stdout + plain.stdout)
    r = gen_text("lrshift-letvalues", ["--class", "lrshift~", "--setup", "lrshift_tilde_setup", "--src",
                                       src("src/pd/lrshift~.c"), "--letvalues"])
    check("--letvalues: a class whose lets no value sets is refused", r.returncode == 1
          and "no value of the integers -2..8 (each +- 0.00390625) in float creation atoms 0..2 gives it lets other "
          "than" in r.stdout, r.stdout)
    d = os.path.join(work_dir(), "manifest-lv")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "letvalues lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `letvalues` line lists its class", head["letvalues"] == ["lrshift~"], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "letvalues nosuch~\n" + row)
    r = gen_text("manifest-lv-bad", ["--manifest", p, "--out", os.path.join(d, "out")])
    check("read_manifest: a `letvalues` line naming no class row is refused", r.returncode == 1
          and "`letvalues nosuch~` names no class row" in r.stdout, r.stdout)


# A synthetic class shaped as ELSE's xfade~: n channels, its creation atom 0 truncated and clipped to 1..3, make 2n + 1
# signal inlets, the last given a scalar, and n signal outlets; its heap is 16 bytes a channel, and 16 more at a value
# that is not an integer (a heap that steps inside a piece of the grid).
SYNLS = r'''#include "m_pd.h"
static t_class *synls_class;
typedef struct _synls { t_object x_obj; t_float x_f; void *x_buf; size_t x_size; } t_synls;
static t_int *synls_perform(t_int *w)
{
    return w + 1;
}
static void synls_dsp(t_synls *x, t_signal **sp)
{
    (void)x; (void)sp;
    dsp_add(synls_perform, 0);
}
static void *synls_new(t_symbol *s, int ac, t_atom *av)
{
    t_synls *x = (t_synls *)pd_new(synls_class);
    t_float f = ac > 0 ? atom_getfloat(av) : 1;
    t_inlet *mix = 0;
    int i, n = (int)f;
    (void)s;
    n = n < 1 ? 1 : n > 3 ? 3 : n;
    x->x_f = 0;
    for (i = 1; i < 2 * n + 1; i++) mix = inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    pd_float((t_pd *)mix, 0.5);
    for (i = 0; i < n; i++) outlet_new(&x->x_obj, &s_signal);
    x->x_size = 16 * n + (f == (int)f ? 0 : 16);
    x->x_buf = getbytes(x->x_size);
    return x;
}
static void synls_free(t_synls *x)
{
    freebytes(x->x_buf, x->x_size);
}
void synls_tilde_setup(void)
{
    synls_class = class_new(gensym("synls~"), (t_newmethod)synls_new, (t_method)synls_free, sizeof(t_synls), 0,
                            A_GIMME, 0);
    CLASS_MAINSIGNALIN(synls_class, t_synls, x_f);
    class_addmethod(synls_class, (t_method)synls_dsp, gensym("dsp"), A_CANT, 0);
}
'''

# A synthetic control class shaped as ELSE's router and delace: n float outlets, its creation atom 0 truncated and
# clipped to 1..4; a float goes out of the outlet its right inlet's float names, and a list sends its atom k out of
# outlet k, for each k below n.
SYNRT = r'''#include "m_pd.h"
static t_class *synrt_class;
typedef struct _synrt { t_object x_obj; t_float x_sel; int x_n; t_outlet **x_outs; } t_synrt;
static void synrt_float(t_synrt *x, t_floatarg f)
{
    int o = (int)x->x_sel;
    if (o >= 0 && o < x->x_n) outlet_float(x->x_outs[o], f);
}
static void synrt_list(t_synrt *x, t_symbol *s, int ac, t_atom *av)
{
    int k;
    (void)s;
    for (k = 0; k < ac && k < x->x_n; k++) outlet_float(x->x_outs[k], atom_getfloat(av + k));
}
static void *synrt_new(t_floatarg f)
{
    t_synrt *x = (t_synrt *)pd_new(synrt_class);
    int i, n = (int)f;
    n = n < 1 ? 1 : n > 4 ? 4 : n;
    x->x_n = n;
    x->x_sel = 0;
    floatinlet_new(&x->x_obj, &x->x_sel);
    x->x_outs = (t_outlet **)getbytes(n * sizeof(t_outlet *));
    for (i = 0; i < n; i++) x->x_outs[i] = outlet_new(&x->x_obj, &s_float);
    return x;
}
static void synrt_free(t_synrt *x)
{
    freebytes(x->x_outs, x->x_n * sizeof(t_outlet *));
}
void synrt_setup(void)
{
    synrt_class = class_new(gensym("synrt"), (t_newmethod)synrt_new, (t_method)synrt_free, sizeof(t_synrt), 0,
                            A_DEFFLOAT, 0);
    class_addfloat(synrt_class, synrt_float);
    class_addlist(synrt_class, synrt_list);
}
'''


def test_letshapes():
    """`--letshapes` (a manifest's `letshapes` line) measures the lets at the values a one-entry `letvalues` line leaves
    out: on synls~, a row per run of grid pieces of other lets, the heap the largest over the run's points, the scalar
    inlet `ctor`, and the format line 12; on synrt, each row's `sends` and list outlets, measured with the inlet values
    0..n-1 and an outlet first reached by the long list counted once (`measure_sends`' `inlet_values` and
    `first_reach`, which the class's own `sends` line is measured without); the line refused without `--letvalues`, for
    a `letvalues` line of two entries, and in a manifest naming no class row. The helpers: `letvalue_runs`,
    `piece_points`, `row_inlet_values`."""
    pieces = [(None, (-2, False), "a"), ((-2, True), (-2, True), "a"), ((-2, False), (-1, False), "b"),
              ((-1, True), (-1, True), "b")]
    check("letvalue_runs joins adjacent pieces of the same lets",
          g.letvalue_runs(pieces) == [(None, (-2, True), "a", [0, 1]), ((-2, False), (-1, True), "b", [2, 3])],
          g.letvalue_runs(pieces))
    e = g.LETVALUE_EPS
    check("piece_points: below the grid, an integer, an open piece",
          (g.piece_points(None, (-2, False)), g.piece_points((3, True), (3, True)), g.piece_points((3, False), (4, False)))
          == ([g.LETVALUE_LOW, -2 - e], [3], [3 + e, 4 - e]))
    check("row_inlet_values: SEND_INLET_VALUES and 0..n-1, n the largest point rounded up",
          g.row_inlet_values([3, 3 + e, 4 - e]) == [None, "1", "100", "0", "2", "3"]
          and g.row_inlet_values([-1]) == [None, "1", "100", "0"], g.row_inlet_values([3, 3 + e, 4 - e]))
    w = work_dir()
    paths = {}
    for stem, text in (("synls", SYNLS), ("synrt", SYNRT)):
        paths[stem] = os.path.join(w, stem + ".c")
        with open(paths[stem], "w") as f:
            f.write(text)
    ls = ["--class", "synls~", "--setup", "synls_tilde_setup", "--src", paths["synls"]]
    plain = gen_text("synls-lv", ls + ["--letvalues"])
    r = gen_text("synls-ls", ls + ["--letvalues", "--letshapes"])
    want = ("letshapes          arg0=2..<3 in s s s s s out s s heap 48 scalars 4=ctor ; arg0=3..<=8 in s s s s s s s "
            "out s s s heap 64 scalars 6=ctor\n")
    check("--letshapes: synls~'s rows after its `letvalues` line, `format 12` first", plain.returncode == 0
          and "inlet_scalars      2=ctor\nletvalues          arg0=<2\n" in plain.stdout
          and r.stdout == "%-19s12\n" % "format" + plain.stdout + want, r.stdout + plain.stdout)
    rt = ["--class", "synrt", "--setup", "synrt_setup", "--src", paths["synrt"]]
    plain = gen_text("synrt-lv", rt + ["--letvalues"])
    r = gen_text("synrt-ls", rt + ["--letvalues", "--letshapes"])
    want = ("letshapes          arg0=2..<3 in c c:float out c:float c:float heap 16 sends float=0:1,1:1 list=0:1,1:1 ; "
            "arg0=3..<4 in c c:float out c:float c:float c:float heap 32 sends float=0:1,1:1,2:1 list=0:1,1:1,2:1 ; "
            "arg0=4..<=8 in c c:float out c:float c:float c:float c:float heap 32 sends float=0:1,1:1,2:1,3:1 "
            "list=0:1,1:1,2:1,3:1\n")
    check("--letshapes: synrt's rows with their sends, the class's own line as without the flag", plain.returncode == 0
          and "sends              float=0:1 list=0:1\nletvalues          arg0=<2\n" in plain.stdout
          and r.stdout == "%-19s12\n" % "format" + plain.stdout + want, r.stdout + plain.stdout)
    exe = g.build_class("synrt", "synrt_setup", paths["synrt"], [], w, extrt_obj())
    d = g.shape_describe(exe, "synrt", "4")
    old = g.measure_sends(exe, "synrt", ["4"], d)
    new = g.measure_sends(exe, "synrt", ["4"], d, inlet_values=g.row_inlet_values([4]), first_reach=True)
    check("measure_sends at synrt 4: the class's measurement misses outlets 2 and 3 for a float and calls the long "
          "list's outlet 3 unbounded; a row's reaches each once", old == "float=0:1,1:1 list=0:1,1:1,2:1,3:unbounded"
          and new == "float=0:1,1:1,2:1,3:1 list=0:1,1:1,2:1,3:1", (old, new))
    r = gen_text("synls-ls-only", ls + ["--letshapes"])
    check("--letshapes without --letvalues is refused", r.returncode == 1
          and "externals: synls~: refused: its manifest lists it under `letshapes` and not under `letvalues`" in r.stdout,
          r.stdout)
    path = os.path.join(w, "synlv.c")
    with open(path, "w") as f:
        f.write(SYNLV)
    r = gen_text("synlv-ls", ["--class", "synlv~", "--setup", "synlv_tilde_setup", "--src", path, "--letvalues",
                              "--letshapes"])
    check("--letshapes on a `letvalues` line of two entries is refused", r.returncode == 1
          and "its manifest lists it under `letshapes`, and its `letvalues` line (`arg0=<3 arg1=<2`) is not one entry"
          in r.stdout, r.stdout)
    d = os.path.join(w, "manifest-ls")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "letshapes lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `letshapes` line lists its class", head["letshapes"] == ["lrshift~"], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "letshapes nosuch~\n" + row)
    r = gen_text("manifest-ls-bad", ["--manifest", p, "--out", os.path.join(d, "out")])
    check("read_manifest: a `letshapes` line naming no class row is refused", r.returncode == 1
          and "`letshapes nosuch~` names no class row" in r.stdout, r.stdout)


# Synthetic control classes that send the list they got, each shaped as an ELSE class (docs/DESIGN-externals.md 2.11,
# *Lists: what each class sends*). synum, as unmerge: n = creation atom 0 truncated and clipped to 2..3 (2 when absent),
# the group size g its atom 1 or the float of its inlet 1, truncated and at least 1; a list's atoms past n * g go out
# of outlet n, then the groups out of outlets n-1 down to 0, a float for one atom. syndl, as delace: n outlets the same
# way, a list dealt out of outlets n-1 down to 0 (size = ceil(L / n), step = ceil(L / size)). synce, as ceil: the list
# again from its one outlet, each atom rounded up, nothing for an empty list; synqz, as quantizer, an empty list too.
# synlp, as loop: one float per count from the list's first atom to its second (at most 8), so what it sends is set by
# the values. synop, as op: a result of max(L, k) atoms, k its float creation atoms (1 when none) or 1 once a float
# reaches its inlet 1 (`right`), in a buffer it grows to the longest result (a float, k 1, needs none). synsl, as slice:
# a list cut at the count n (creation atom 0 or the float of inlet 1, truncated), the part past n out of outlet 1 first
# (the last -n atoms for a negative n), all of it out of outlet 0 at n 0 or n >= L; a float out of outlet 0 at n >= 0,
# else outlet 1.
SYNLIST = r'''#include "m_pd.h"
static void out_atoms(t_outlet *o, int ac, t_atom *av)
{
    if (ac == 1) outlet_float(o, atom_getfloat(av));
    else outlet_list(o, &s_list, ac, av);
}
static int clip_n(int ac, t_atom *av)
{
    int n = ac > 0 ? (int)atom_getfloat(av) : 2;
    return n < 2 ? 2 : n > 3 ? 3 : n;
}

static t_class *synum_class;
typedef struct _synum { t_object x_obj; t_float x_s; int x_n; t_outlet *x_outs[4]; } t_synum;
static void synum_list(t_synum *x, t_symbol *s, int ac, t_atom *av)
{
    int g = (int)x->x_s, i, n = x->x_n;
    (void)s;
    if (g < 1) g = 1;
    if (ac > n * g) out_atoms(x->x_outs[n], ac - n * g, av + n * g);
    for (i = n - 1; i >= 0; i--) {
        int a = i * g, b = (i + 1) * g < ac ? (i + 1) * g : ac;
        if (a < b) out_atoms(x->x_outs[i], b - a, av + a);
    }
}
static void *synum_new(t_symbol *s, int ac, t_atom *av)
{
    t_synum *x = (t_synum *)pd_new(synum_class);
    int i;
    (void)s;
    x->x_n = clip_n(ac, av);
    x->x_s = ac > 1 ? atom_getfloat(av + 1) : 0;
    floatinlet_new(&x->x_obj, &x->x_s);
    x->x_outs[0] = outlet_new(&x->x_obj, &s_list);
    for (i = 1; i <= x->x_n; i++) x->x_outs[i] = outlet_new(&x->x_obj, 0);
    return x;
}

static t_class *syndl_class;
typedef struct _syndl { t_object x_obj; int x_n; t_outlet *x_outs[3]; } t_syndl;
static void syndl_list(t_syndl *x, t_symbol *s, int ac, t_atom *av)
{
    t_atom buf[64];
    int i, j, k, n = x->x_n, size, step;
    (void)s;
    if (ac < 1 || ac > 64) return;
    size = (ac + n - 1) / n;
    step = (ac + size - 1) / size;
    for (i = n - 1; i >= 0; i--) {
        for (j = i, k = 0; j < ac; j += step) buf[k++] = av[j];
        if (k) out_atoms(x->x_outs[i], k, buf);
    }
}
static void *syndl_new(t_symbol *s, int ac, t_atom *av)
{
    t_syndl *x = (t_syndl *)pd_new(syndl_class);
    int i;
    (void)s;
    x->x_n = clip_n(ac, av);
    x->x_outs[0] = outlet_new(&x->x_obj, &s_list);
    for (i = 1; i < x->x_n; i++) x->x_outs[i] = outlet_new(&x->x_obj, 0);
    return x;
}

static t_class *synce_class, *synqz_class;
typedef struct _synce { t_object x_obj; } t_synce;
static void synce_up(t_synce *x, int ac, t_atom *av)
{
    t_atom buf[64];
    int i;
    for (i = 0; i < ac && i < 64; i++) SETFLOAT(buf + i, (t_float)(int)(atom_getfloat(av + i) + 0.999f));
    outlet_list(x->x_obj.ob_outlet, &s_list, i, buf);
}
static void synce_list(t_synce *x, t_symbol *s, int ac, t_atom *av)
{
    (void)s;
    if (ac) synce_up(x, ac, av);
}
static void synqz_list(t_synce *x, t_symbol *s, int ac, t_atom *av)
{
    (void)s;
    synce_up(x, ac, av);
}
static void *synce_new(void)
{
    t_synce *x = (t_synce *)pd_new(synce_class);
    outlet_new(&x->x_obj, 0);
    return x;
}
static void *synqz_new(void)
{
    t_synce *x = (t_synce *)pd_new(synqz_class);
    outlet_new(&x->x_obj, 0);
    return x;
}

static t_class *synlp_class;
static void synlp_list(t_synce *x, t_symbol *s, int ac, t_atom *av)
{
    t_float a = atom_getfloatarg(0, ac, av), b = ac > 1 ? atom_getfloat(av + 1) : a;
    int k;
    (void)s;
    for (k = 0; a <= b && k < 8; a++, k++) outlet_float(x->x_obj.ob_outlet, a);
}
static void *synlp_new(void)
{
    t_synce *x = (t_synce *)pd_new(synlp_class);
    outlet_new(&x->x_obj, 0);
    return x;
}

static t_class *synop_class;
typedef struct _synop { t_object x_obj; int x_k; t_float *x_val; t_atom *x_out; int x_outn; } t_synop;
static void synop_do(t_synop *x, int ac, t_atom *av)
{
    int i, n = ac > x->x_k ? ac : x->x_k;
    if (n == 1) {
        outlet_float(x->x_obj.ob_outlet, atom_getfloat(av) + x->x_val[0]);
        return;
    }
    if (n > x->x_outn) {
        x->x_out = (t_atom *)resizebytes(x->x_out, x->x_outn * sizeof(t_atom), n * sizeof(t_atom));
        x->x_outn = n;
    }
    for (i = 0; i < n; i++) SETFLOAT(x->x_out + i, atom_getfloat(av + i % ac) + x->x_val[i % x->x_k]);
    outlet_list(x->x_obj.ob_outlet, &s_list, n, x->x_out);
}
static void synop_float(t_synop *x, t_floatarg f)
{
    t_atom a;
    SETFLOAT(&a, f);
    synop_do(x, 1, &a);
}
static void synop_list(t_synop *x, t_symbol *s, int ac, t_atom *av)
{
    (void)s;
    if (ac) synop_do(x, ac, av);
}
static void synop_right(t_synop *x, t_floatarg f)
{
    x->x_val = (t_float *)resizebytes(x->x_val, x->x_k * sizeof(t_float), sizeof(t_float));
    x->x_k = 1;
    x->x_val[0] = f;
}
static void *synop_new(t_symbol *s, int ac, t_atom *av)
{
    t_synop *x = (t_synop *)pd_new(synop_class);
    int i;
    (void)s;
    if (ac && av->a_type == A_SYMBOL) ac--, av++;
    x->x_k = ac > 0 ? ac : 1;
    x->x_val = (t_float *)getbytes(x->x_k * sizeof(t_float));
    for (i = 0; i < ac; i++) x->x_val[i] = atom_getfloat(av + i);
    x->x_out = 0;
    x->x_outn = 0;
    inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_float, gensym("right"));
    outlet_new(&x->x_obj, &s_list);
    return x;
}
static void synop_free(t_synop *x)
{
    freebytes(x->x_val, x->x_k * sizeof(t_float));
    if (x->x_out) freebytes(x->x_out, x->x_outn * sizeof(t_atom));
}

static t_class *synsl_class;
typedef struct _synsl { t_object x_obj; t_float x_n; t_outlet *x_lo, *x_hi; } t_synsl;
static void synsl_list(t_synsl *x, t_symbol *s, int ac, t_atom *av)
{
    int n = (int)x->x_n, cut;
    if (!ac) return;
    if (ac == 1) {
        outlet_float(n >= 0 ? x->x_lo : x->x_hi, atom_getfloat(av));
        return;
    }
    cut = n == 0 || n >= ac ? ac : n > 0 ? n : -n >= ac ? 0 : ac + n;
    if (cut < ac) outlet_anything(x->x_hi, s, ac - cut, av + cut);
    if (cut > 0) outlet_anything(x->x_lo, s, cut, av);
}
static void *synsl_new(t_floatarg f)
{
    t_synsl *x = (t_synsl *)pd_new(synsl_class);
    x->x_n = f;
    floatinlet_new(&x->x_obj, &x->x_n);
    x->x_lo = outlet_new(&x->x_obj, &s_list);
    x->x_hi = outlet_new(&x->x_obj, &s_list);
    return x;
}

void synlist_setup(void)
{
    synum_class = class_new(gensym("synum"), (t_newmethod)synum_new, 0, sizeof(t_synum), 0, A_GIMME, 0);
    class_addlist(synum_class, synum_list);
    syndl_class = class_new(gensym("syndl"), (t_newmethod)syndl_new, 0, sizeof(t_syndl), 0, A_GIMME, 0);
    class_addlist(syndl_class, syndl_list);
    synce_class = class_new(gensym("synce"), (t_newmethod)synce_new, 0, sizeof(t_synce), 0, 0);
    class_addlist(synce_class, synce_list);
    synqz_class = class_new(gensym("synqz"), (t_newmethod)synqz_new, 0, sizeof(t_synce), 0, 0);
    class_addlist(synqz_class, synqz_list);
    synlp_class = class_new(gensym("synlp"), (t_newmethod)synlp_new, 0, sizeof(t_synce), 0, 0);
    class_addlist(synlp_class, synlp_list);
    synop_class = class_new(gensym("synop"), (t_newmethod)synop_new, (t_method)synop_free, sizeof(t_synop), 0,
                            A_GIMME, 0);
    class_addfloat(synop_class, synop_float);
    class_addlist(synop_class, synop_list);
    class_addmethod(synop_class, (t_method)synop_right, gensym("right"), A_FLOAT, 0);
    synsl_class = class_new(gensym("synsl"), (t_newmethod)synsl_new, 0, sizeof(t_synsl), 0, A_DEFFLOAT, 0);
    class_addlist(synsl_class, synsl_list);
}
'''


def test_listsends():
    """`--listsends` (a manifest's `listsends` line) measures what a float and the lists of 0..16 atoms send and writes
    the first rule that predicts every call (`fit_listsends`), with the format line 13: on synum, after its `letshapes`
    rows, `groups:1:1` (atom for atom, the group size its creation atom 1 or its inlet 1's float); on syndl `deal`; on
    synce `each:0`; on synqz `each:0` with its empty list's `@0=0:0`; on synop `widest:0` for both methods and its
    list's heap (`msgheap list ...`, `listsends_msgheap`); on synsl `split:0:1` and two `c:list1` outlets (refused
    without the flag: `list_outlets`); on synlp, which counts from the values, no line and the
    first call by which every rule has missed one printed. Refused on a class with no `list` method or no `c:list1`
    outlet; a manifest's `listsends` line lists its class. The helpers: `listsends_vectors`, `listsends_predict`."""
    w = work_dir()
    path = os.path.join(w, "synlist.c")
    with open(path, "w") as f:
        f.write(SYNLIST)
    base = ["--setup", "synlist_setup", "--src", path]
    out = {}
    for cls, extra in (("synum", ["--letvalues", "--letshapes"]), ("syndl", []), ("synce", []), ("synqz", []),
                       ("synop", []), ("synlp", [])):
        out[cls] = (gen_text(cls, ["--class", cls] + base + extra), gen_text(cls + "-ls", ["--class", cls] + base + extra
                                                                                + ["--listsends"]))
    fmt = "%-19s13\n" % "format"
    for cls, line in (("synum", "listsends          list=groups:1:1\n"), ("syndl", "listsends          list=deal\n"),
                      ("synce", "listsends          list=each:0\n"), ("synqz", "listsends          list=each:0@0=0:0\n"),
                      ("synop", "listsends          float=widest:0 list=widest:0\nmsgheap            list count * 16 + 16 "
                                "peak\n")):
        plain, r = out[cls]
        head = plain.stdout.replace("%-19s12\n" % "format", "")
        check("--listsends: %s's line, `%s`, last, `format 13` first, the rest as without the flag" % (cls, line.split("\n")[0].split()[1]),
              plain.returncode == 0 and r.returncode == 0 and "listsends" not in plain.stdout
              and r.stdout == fmt + head + line, r.stdout + plain.stdout)
    plain, r = gen_text("synsl", ["--class", "synsl"] + base), gen_text("synsl-ls", ["--class", "synsl"] + base
                                                                          + ["--listsends"])
    check("--listsends: synsl, cut at its count, `split:0:1` (atom for atom, negative counts too) and both its list "
          "outlets `c:list1`; without the flag its outlet 1, which no float reaches at a count of 0 or more, is refused",
          plain.returncode == 1 and "synsl: refused: outlet 1 is a list outlet whose length is " in plain.stdout
          and r.returncode == 0 and r.stdout.startswith(fmt) and "\noutlets            c:list1 c:list1\n" in r.stdout
          and r.stdout.endswith("\nlistsends          list=split:0:1\n"), r.stdout + plain.stdout)
    plain, r = out["synlp"]
    note = ("externals: synlp: listsends `list`: no rule predicts every call; by this one each has missed one: `synlp`, "
            "then `list 1 2`: it sent outlet 0 `1`; outlet 0 `2`\n")
    check("--listsends: synlp, which counts from the values, gets no line, the call by which every rule has missed one "
          "printed", plain.returncode == 0 and r.returncode == 0 and r.stdout == note + plain.stdout,
          r.stdout + plain.stdout)
    for d, why in (({"methods": ["float"], "inlets": ["c"], "outlets": ["c:list1"]}, "it has no `list` method"),
                   ({"methods": ["list"], "inlets": ["c"], "outlets": ["c:float"]},
                    "it has no `c:list1` outlet at its lines or a `letshapes` row")):
        try:
            g.measure_listsends(None, "x", [""], d, None)
            got = None
        except g.Refused as e:
            got = str(e)
        check("measure_listsends refuses a class for which %s" % why,
              got == "its manifest lists it under `listsends`, and " + why, got)
    vecs = g.listsends_vectors(["", "3"], "arg0=3..<4 in c out c c heap 0")
    e = g.LETVALUE_EPS
    check("listsends_vectors: the class's vectors, a row's grid points, each atom 0..2 at 0..4 and -1..-3 +- 2^-8, "
          "each once",
          vecs[:5] == ["", "3", g.value_text(3 + e), g.value_text(4 - e), g.value_text(-e)]
          and "1 1 %s" % g.value_text(4 + e) in vecs and "1 1 %s" % g.value_text(-3 - e) in vecs
          and len(vecs) == len(set(vecs)) == 2 + 2 + 3 * 24 - 3, vecs)
    call = dict(vector="3", outlets=3, writes=[], n=4, atoms=["1", "2", "3", "4"], sent=[])
    check("listsends_predict: `deal` of 4 atoms into three outlets, `groups` of the inlet's 2",
          g.listsends_predict(("deal", None), call) == [(2, ["3"]), (1, ["2", "4"]), (0, ["1", "3"])]
          and g.listsends_predict(("groups", (1, 1)), dict(call, writes=[(1, "2")])) == [(1, ["3", "4"]), (0, ["1", "2"])],
          g.listsends_predict(("deal", None), call))
    split = [g.listsends_predict(("split", (0, 1)), dict(call, vector=v, writes=w, n=n, atoms=call["atoms"][:n]))
             for v, w, n in (("3", [], 4), ("-3", [], 4), ("3", [(1, "-1.5")], 4), ("", [], 4), ("-3", [], 1),
                             ("-5", [], 4))]
    check("listsends_predict: `split` of 4 atoms at 3, -3, inlet 1's -1.5 (-1) and none; a float at -3; 4 atoms at -5",
          split == [[(1, ["4"]), (0, ["1", "2", "3"])], [(1, ["2", "3", "4"]), (0, ["1"])],
                    [(1, ["4"]), (0, ["1", "2", "3"])], [(0, ["1", "2", "3", "4"])], [(1, ["1"])],
                    [(1, ["1", "2", "3", "4"])]], split)
    d = os.path.join(w, "manifest-lsends")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "listsends lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `listsends` line lists its class", head["listsends"] == ["lrshift~"], head)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "listsends nosuch\n" + row)
    r = gen_text("manifest-lsends-bad", ["--manifest", p, "--out", os.path.join(d, "out")])
    check("read_manifest: a `listsends` line naming no class row is refused", r.returncode == 1
          and "`listsends nosuch` names no class row" in r.stdout, r.stdout)


# Synthetic control classes with `symbol` and `anything` methods (docs/DESIGN-externals.md 2.12). synsb, as cyclone's
# onebang: a bang out of its one outlet for a bang, a symbol or any other message; synss sends the symbol it got (and an
# `anything` message's selector) on, as a symbol; synsm a bang out of its left outlet for a symbol and an `anything`
# message's selector as a symbol out of its right one, so only its `symbol` slot keeps to floats.
SYNSYM = r'''#include "m_pd.h"
static t_class *synsb_class, *synss_class, *synsm_class;
typedef struct _synsb { t_object x_obj; t_outlet *x_right; } t_synsb;
static void synsb_bang(t_synsb *x) { outlet_bang(x->x_obj.ob_outlet); }
static void synsb_symbol(t_synsb *x, t_symbol *s) { (void)s; synsb_bang(x); }
static void synsb_anything(t_synsb *x, t_symbol *s, int ac, t_atom *av) { (void)s; (void)ac; (void)av; synsb_bang(x); }
static void synss_symbol(t_synsb *x, t_symbol *s) { outlet_symbol(x->x_obj.ob_outlet, s); }
static void synss_anything(t_synsb *x, t_symbol *s, int ac, t_atom *av) { (void)ac; (void)av; synss_symbol(x, s); }
static void synsm_anything(t_synsb *x, t_symbol *s, int ac, t_atom *av) { (void)ac; (void)av; outlet_symbol(x->x_right, s); }
static void *syn_new(t_class *c, t_symbol *kind)
{
    t_synsb *x = (t_synsb *)pd_new(c);
    outlet_new(&x->x_obj, kind);
    return x;
}
static void *synsb_new(void) { return syn_new(synsb_class, &s_bang); }
static void *synss_new(void) { return syn_new(synss_class, 0); }
static void *synsm_new(void)
{
    t_synsb *x = (t_synsb *)syn_new(synsm_class, &s_bang);
    x->x_right = outlet_new(&x->x_obj, 0);
    return x;
}
void synsym_setup(void)
{
    synsb_class = class_new(gensym("synsb"), (t_newmethod)synsb_new, 0, sizeof(t_synsb), 0, 0);
    class_addbang(synsb_class, synsb_bang);
    class_addsymbol(synsb_class, synsb_symbol);
    class_addanything(synsb_class, synsb_anything);
    synss_class = class_new(gensym("synss"), (t_newmethod)synss_new, 0, sizeof(t_synsb), 0, 0);
    class_addbang(synss_class, synsb_bang);
    class_addsymbol(synss_class, synss_symbol);
    class_addanything(synss_class, synss_anything);
    synsm_class = class_new(gensym("synsm"), (t_newmethod)synsm_new, 0, sizeof(t_synsb), 0, 0);
    class_addbang(synsm_class, synsb_bang);
    class_addsymbol(synsm_class, synsb_symbol);
    class_addanything(synsm_class, synsm_anything);
}
'''


def test_symatoms():
    """`--symatoms` (a manifest's `symatoms` line) probes the `symbol` and `anything` slots with a name at atom 0
    (`measure_symatoms`) and admits a slot whose probes send only floats in its outlets' shapes and take no heap, with
    the format line 15: synsb, as onebang, `symbol=0 anything=0`; synss, which sends the name on as a symbol, no line
    and a note per slot; synsm `symbol=0` alone. Refused on a class with neither slot or with no `sends` line; a
    manifest's `symatoms` line lists its class."""
    w = work_dir()
    path = os.path.join(w, "synsym.c")
    with open(path, "w") as f:
        f.write(SYNSYM)
    base = ["--setup", "synsym_setup", "--src", path]
    fmt = "%-19s15\n" % "format"
    for cls, line, notes in (
            ("synsb", "symatoms           symbol=0 anything=0\n", []),
            ("synss", None, ["symatoms `symbol`: not admitted: `symbol x` into `synss `: it sends `symbol` from outlet 0",
                             "symatoms `anything`: not admitted: `x 1 2 3` into `synss `: it sends `symbol` from outlet 0"]),
            ("synsm", "symatoms           symbol=0\n",
             ["symatoms `anything`: not admitted: `x 1 2 3` into `synsm `: it sends `symbol` from outlet 1"])):
        plain = gen_text(cls, ["--class", cls] + base)
        r = gen_text(cls + "-sa", ["--class", cls] + base + ["--symatoms"])
        said = "".join("externals: %s: %s\n" % (cls, n) for n in notes)
        want = said + (fmt + plain.stdout + line if line else plain.stdout)
        check("--symatoms: %s, %s" % (cls, line.split(None, 1)[1].strip() if line else "no line, a note per slot"),
              plain.returncode == 0 and r.returncode == 0 and "symatoms" not in plain.stdout and r.stdout == want,
              r.stdout + "\n--- want\n" + want)
    check("symatoms_probes: `symbol x`; an `anything` selector that is no method, with the short list and alone",
          g.symatoms_probes("symbol", ["symbol"]) == ["symbol x"]
          and g.symatoms_probes("anything", ["anything", "x"]) == ["y 1 2 3", "y"],
          g.symatoms_probes("anything", ["anything", "x"]))
    check("outlet_atoms: a bang outlet 0 atoms, a float 1, a `list3` 3, any other none",
          [g.outlet_atoms(t) for t in ("c:bang", "c:float", "c:list3", "c", "c:anything")] == [0, 1, 3, None, None])
    rows = [["d", "heap_hi 10"], ["emit", "0", "0", "2", "float", "1"], ["msg", "ok"], ["d", "heap_hi 10"]]
    check("symatoms_fits: a float out of a float outlet keeps to a float-only call; out of a bang outlet, a heap that "
          "grows, a post and a failed call do not",
          g.symatoms_fits(rows, ["c:float"]) is None
          and g.symatoms_fits(rows, ["c:bang"]) == "it sends 1 atom(s) from outlet 0, a `c:bang` outlet"
          and g.symatoms_fits(rows[:3] + [["d", "heap_hi 26"]], ["c:float"]) == "it takes heap (10 -> 26 bytes)"
          and g.symatoms_fits([["post", "1", "x: bad"]], ["c:float"]) == "it posts `x: bad`"
          and g.symatoms_fits([["msg", "failed"]], ["c:float"]) == "the call failed",
          g.symatoms_fits(rows, ["c:bang"]))
    for d, sends, why in (({"methods": ["bang", "list"]}, "bang=0:1 list=0:1", "it has no `symbol` or `anything` method"),
                          ({"methods": ["symbol"]}, None, "it has no `sends` line (a signal let)")):
        try:
            g.measure_symatoms(None, "x", [""], d, sends, set())
            got = None
        except g.Refused as e:
            got = str(e)
        check("measure_symatoms refuses a class for which %s" % why,
              got == "its manifest lists it under `symatoms`, and " + why, got)
    d = os.path.join(w, "manifest-symatoms")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "symatoms lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `symatoms` line lists its class", head["symatoms"] == ["lrshift~"], head)


def synlist_named():
    """SYNLIST with its atoms sent as they are (synum and syndl send one atom as `atom_getfloat` of it), and an
    `anything` method of syndl that deals the message with its selector first, as ELSE's unmerge has."""
    text = SYNLIST
    for old, new in (
            ("    if (ac == 1) outlet_float(o, atom_getfloat(av));\n    else outlet_list(", "    outlet_list("),
            ("static void *syndl_new(", """static void syndl_any(t_syndl *x, t_symbol *s, int ac, t_atom *av)
{
    t_atom b[65];
    int i;
    SETSYMBOL(b, s);
    for (i = 0; i < ac && i < 64; i++) b[i + 1] = av[i];
    syndl_list(x, &s_list, i + 1, b);
}
static void *syndl_new("""),
            ("    class_addlist(syndl_class, syndl_list);\n",
             "    class_addlist(syndl_class, syndl_list);\n    class_addanything(syndl_class, syndl_any);\n")):
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    return text


def test_symatoms_dealt():
    """`--symatoms` beside `--listsends`: a class whose `listsends` rule places each atom (`dealt_rule`) has its `list`
    and `anything` slots probed with names at every atom (`symatoms_dealt_probes`) and admitted as `<slot>=*`, format
    22, when what is sent is what the rule gives (`dealt_misfit`): the named syndl `list=* anything=*`, the named synum
    `list=*` at its `letshapes` rows and after a float into its group size inlet. SYNLIST's own syndl and synum, which
    send a name alone as the float 0, and synce, whose rule makes the atoms it sends, get no line. A class with an
    `outshapes` line may post for a call that sends nothing. No rule that places atoms for a class whose empty list
    sends."""
    w = work_dir()
    path, own = os.path.join(w, "synlistn.c"), os.path.join(w, "synlist.c")
    for p, text in ((path, synlist_named()), (own, SYNLIST)):
        with open(p, "w") as f:
            f.write(text)
    rows = ["--letvalues", "--letshapes"]
    for cls, opts, line in (("syndl", [], "symatoms           list=* anything=*\n"),
                            ("synum", rows, "symatoms           list=*\n")):
        args = ["--class", cls, "--setup", "synlist_setup", "--src", path, "--listsends"] + opts
        plain, r = gen_text(cls + "-dl", args), gen_text(cls + "-dl-sa", args + ["--symatoms"])
        want = plain.stdout.replace("%-19s13\n" % "format", "%-19s%d\n" % ("format", g.SYMATOMS_DEALT_FORMAT)) + line
        check("--listsends --symatoms: %s, `%s`, format 22, the rest as without the flag" % (cls, line.split(None, 1)[1].strip()),
              plain.returncode == 0 and r.returncode == 0 and r.stdout == want and g.SYMATOMS_DEALT_FORMAT == 22,
              r.stdout + "\n--- want\n" + want)
    for cls, opts, why in (
            ("syndl", [], "`list x0` into `syndl `: it sends `float 0` from outlet 0, not what its `listsends` rule gives"),
            ("synum", rows, "`list x0` into `synum `: it sends `float 0` from outlet 0, not what its `listsends` rule "
             "gives")):
        args = ["--class", cls, "--setup", "synlist_setup", "--src", own, "--listsends"] + opts
        plain, r = gen_text(cls + "-ow", args), gen_text(cls + "-ow-sa", args + ["--symatoms"])
        want = "externals: %s: symatoms `list`: not admitted: %s\n" % (cls, why) + plain.stdout
        check("--listsends --symatoms: SYNLIST's %s sends a name alone as 0, so its slot is not admitted" % cls,
              plain.returncode == 0 and r.returncode == 0 and r.stdout == want, r.stdout + "\n--- want\n" + want)
    r = gen_text("synce-dl", ["--class", "synce", "--setup", "synlist_setup", "--src", path, "--listsends", "--symatoms"])
    check("--listsends --symatoms: synce, whose rule places no atom, is refused as a class with neither slot",
          r.returncode == 1 and "it has no `symbol` or `anything` method" in r.stdout, r.stdout)
    check("dealt_rule: the `list` entry of `groups`, `split` and `deal`, an `@0` suffix aside; none of the others",
          [g.dealt_rule(v) for v in ("list=groups:1:2", "float=each:0 list=split:0:1@0=0:0", "list=deal", "list=each:0",
                                     "float=widest:0 list=widest:0", None)]
          == [("groups", (1, 2)), ("split", (0, 1)), ("deal", None), None, None, None])
    got = g.symatoms_dealt_probes("list", ["list"])
    check("symatoms_dealt_probes: a name first, in the middle, last and at every atom of 1..9 atoms, each once; an "
          "`anything` message's selector its atom 0",
          got[:7] == ["list x0", "list x0 2", "list 1 x1", "list x0 x1", "list x0 2 3", "list 1 x1 3", "list 1 2 x2"]
          and len(got) == len(set(got)) and max(len(t.split()) for t in got) == g.SYMATOMS_DEALT_TOP + 1
          and g.symatoms_dealt_probes("anything", ["anything", "x"])[:4] == ["y", "y 2", "y x1", "y 2 3"],
          (got[:7], g.symatoms_dealt_probes("anything", ["anything", "x"])[:4]))
    sent = [(1, "symbol", ["a"]), (0, "list", ["1", "b"])]
    want = [(1, ["a"]), (0, ["1", "b"])]
    check("dealt_misfit: the rule's messages by outlet, order and atom, one atom as `list`, `float` or `symbol`",
          g.dealt_misfit(sent, want) is None and g.dealt_misfit([(1, "list", ["a"])] + sent[1:], want) is None
          and g.dealt_misfit([(0, "float", ["2"])], [(0, ["2.0"])]) is None
          and g.dealt_misfit([(1, "float", ["0"])] + sent[1:], want)
          == "it sends `float 0` from outlet 1, not what its `listsends` rule gives"
          and g.dealt_misfit(sent[::-1], want) is not None and g.dealt_misfit([(1, "a", [])] + sent[1:], want) is not None
          and g.dealt_misfit(sent[:1], want) == "it sends 1 message(s), and its `listsends` rule gives 2"
          and g.dealt_misfit(sent, want[:1]) is not None, g.dealt_misfit(sent, want))
    post = [["d", "heap_hi 10"], ["post", "1", "x: bad"], ["msg", "ok"], ["d", "heap_hi 10"]]
    emit = post[:2] + [["emit", "0", "0", "2", "float", "1"]] + post[2:]
    check("symatoms_fits: a class with an `outshapes` line may post for a call that sends nothing, no other",
          g.symatoms_fits(post, ["c:float"], {0: ["float:f1"]}, "x") is None
          and g.symatoms_fits(emit, ["c:float"], {0: ["float:f1"]}, "x") == "it posts `x: bad`"
          and g.symatoms_fits(post, ["c:float"]) == "it posts `x: bad`",
          g.symatoms_fits(post, ["c:float"], {0: ["float:f1"]}, "x"))
    calls = [dict(vector="", outlets=2, writes=[], n=n, atoms=[str(i + 1) for i in range(n)]) for n in range(5)]
    for c in calls:
        c["sent"] = g.listsends_predict(("deal", None), c) if c["n"] else []
    odd = dict(calls[0], sent=[(1, []), (0, [])])
    check("fit_listsends: `deal` when the empty list sends nothing, no entry when it sends two messages",
          g.fit_listsends("x", "list", calls, ["c"]) == ("list=deal", [])
          and g.fit_listsends("x", "list", [odd] + calls[1:], ["c"])[0] is None,
          g.fit_listsends("x", "list", [odd] + calls[1:], ["c"]))


# Synthetic classes of the outlet shapes: synos sends as ELSE's float2bits does, its float's bits as a `list` of 4 (a
# bang or a float) and `split` two `anything`s of two floats each, `hi` and `lo`; `say(s)` sends `tag <the name it
# got> k 1` (a name given, a constant of its C, a float), `mk(s)` a name it makes from the one it got. syncolon sends
# the selector `a:b`, which the line cannot hold. synecho sends as ELSE's symbol2any does, a bang for a bang and the
# name of `symbol <name>` as the selector of no atom; synmade a name it makes from the one it got as the selector.
# synfun sends as cyclone's listfunnel does, `list <index> <atom>` per atom of what it got, an `anything`'s selector
# first.
SYNOS = r'''#include "m_pd.h"
#include <string.h>
static t_class *synos_class, *syncolon_class, *synecho_class, *synmade_class, *synfun_class;
typedef struct _synos { t_object x_obj; t_float x_f; } t_synos;
static void synos_bits(t_synos *x, t_atom *v)
{
    int i, b = (int)x->x_f;
    for (i = 0; i < 4; i++) SETFLOAT(v + i, (b >> (3 - i)) & 1);
}
static void synos_bang(t_synos *x) { t_atom v[4]; synos_bits(x, v); outlet_anything(x->x_obj.ob_outlet, gensym("list"), 4, v); }
static void synos_float(t_synos *x, t_float f) { x->x_f = f; synos_bang(x); }
static void synos_split(t_synos *x)
{
    t_atom v[4];
    synos_bits(x, v);
    outlet_anything(x->x_obj.ob_outlet, gensym("hi"), 2, v);
    outlet_anything(x->x_obj.ob_outlet, gensym("lo"), 2, v + 2);
}
static void synos_say(t_synos *x, t_symbol *s)
{
    t_atom v[3];
    SETSYMBOL(v, s); SETSYMBOL(v + 1, gensym("k")); SETFLOAT(v + 2, 1);
    outlet_anything(x->x_obj.ob_outlet, gensym("tag"), 3, v);
}
static void synos_mk(t_synos *x, t_symbol *s)
{
    char buf[64];
    t_atom v[1];
    strcpy(buf, s->s_name); strcat(buf, "_made");
    SETSYMBOL(v, gensym(buf));
    outlet_anything(x->x_obj.ob_outlet, gensym("made"), 1, v);
}
static void syncolon_bang(t_synos *x) { outlet_anything(x->x_obj.ob_outlet, gensym("a:b"), 0, 0); }
static void synecho_bang(t_synos *x) { outlet_bang(x->x_obj.ob_outlet); }
static void synecho_symbol(t_synos *x, t_symbol *s) { outlet_anything(x->x_obj.ob_outlet, s, 0, 0); }
static void synmade_symbol(t_synos *x, t_symbol *s)
{
    char buf[64];
    strcpy(buf, s->s_name); strcat(buf, "_m");
    outlet_anything(x->x_obj.ob_outlet, gensym(buf), 0, 0);
}
static void synfun_anything(t_synos *x, t_symbol *s, int argc, t_atom *argv)
{
    t_atom v[2];
    int i, k = 0;
    if (s) { SETFLOAT(v, k++); SETSYMBOL(v + 1, s); outlet_list(x->x_obj.ob_outlet, 0, 2, v); }
    for (i = 0; i < argc; i++, k++) { SETFLOAT(v, k); v[1] = argv[i]; outlet_list(x->x_obj.ob_outlet, 0, 2, v); }
}
static void synfun_float(t_synos *x, t_float f) { t_atom a; SETFLOAT(&a, f); synfun_anything(x, 0, 1, &a); }
static void synfun_symbol(t_synos *x, t_symbol *s) { t_atom a; SETSYMBOL(&a, s); synfun_anything(x, 0, 1, &a); }
static void synfun_list(t_synos *x, t_symbol *s, int argc, t_atom *argv) { synfun_anything(x, 0, argc, argv); }
static void *synos_new(void) { t_synos *x = (t_synos *)pd_new(synos_class); outlet_new(&x->x_obj, &s_anything); return x; }
static void *synfun_new(void) { t_synos *x = (t_synos *)pd_new(synfun_class); outlet_new(&x->x_obj, &s_list); return x; }
static void *syncolon_new(void) { t_synos *x = (t_synos *)pd_new(syncolon_class); outlet_new(&x->x_obj, 0); return x; }
static void *synecho_new(void) { t_synos *x = (t_synos *)pd_new(synecho_class); outlet_new(&x->x_obj, 0); return x; }
static void *synmade_new(void) { t_synos *x = (t_synos *)pd_new(synmade_class); outlet_new(&x->x_obj, 0); return x; }
void synos_setup(void)
{
    synos_class = class_new(gensym("synos"), (t_newmethod)synos_new, 0, sizeof(t_synos), 0, 0);
    class_addbang(synos_class, synos_bang);
    class_addfloat(synos_class, synos_float);
    class_addmethod(synos_class, (t_method)synos_split, gensym("split"), 0);
    class_addmethod(synos_class, (t_method)synos_say, gensym("say"), A_SYMBOL, 0);
    class_addmethod(synos_class, (t_method)synos_mk, gensym("mk"), A_SYMBOL, 0);
    syncolon_class = class_new(gensym("syncolon"), (t_newmethod)syncolon_new, 0, sizeof(t_synos), 0, 0);
    class_addbang(syncolon_class, syncolon_bang);
    synecho_class = class_new(gensym("synecho"), (t_newmethod)synecho_new, 0, sizeof(t_synos), 0, 0);
    class_addbang(synecho_class, synecho_bang);
    class_addsymbol(synecho_class, synecho_symbol);
    synmade_class = class_new(gensym("synmade"), (t_newmethod)synmade_new, 0, sizeof(t_synos), 0, 0);
    class_addsymbol(synmade_class, synmade_symbol);
    synfun_class = class_new(gensym("synfun"), (t_newmethod)synfun_new, 0, sizeof(t_synos), 0, 0);
    class_addfloat(synfun_class, synfun_float);
    class_addsymbol(synfun_class, synfun_symbol);
    class_addlist(synfun_class, synfun_list);
    class_addanything(synfun_class, synfun_anything);
}
'''


def test_outshapes():
    """`--outshapes` (a manifest's `outshapes` line) records each outlet's messages by selector and atom types under
    the `sends` probes (`measure_outshapes`), with the format line 16: synos, as float2bits, `list:f4`, `hi:f2`,
    `lo:f2`, then `say`'s given name, constant and float, `mk`'s made name; every other line as without the option.
    Refused on a selector the line cannot hold (syncolon's `a:b`); `outshape_atoms` joins runs with `+`; a manifest's
    `outshapes` line lists its class. The selector classes (format 17): synecho's `(s)` (the name it was given), whose
    shape admits its `symbol` slot under `--symatoms` as well, synmade's `(n)` (a name it makes), which does not;
    names past atom 0 (format 18): synfun's `list=* anything=*` and `0=list:f2,list:f1+s1`, `symatoms_star_probes`;
    `outshape_fits` and `symatoms_fits` with the shapes and the heap slack."""
    w = work_dir()
    path = os.path.join(w, "synos.c")
    with open(path, "w") as f:
        f.write(SYNOS)
    base = ["--setup", "synos_setup", "--src", path]
    plain = gen_text("synos", ["--class", "synos"] + base)
    r = gen_text("synos-os", ["--class", "synos"] + base + ["--outshapes"])
    line = "outshapes          0=list:f4,hi:f2,lo:f2,tag:s1+ck+f1,made:n1\n"
    want = "%-19s16\n" % "format" + plain.stdout + line
    check("--outshapes: synos, %s" % line.split(None, 1)[1].strip(),
          plain.returncode == 0 and r.returncode == 0 and "outshapes" not in plain.stdout and r.stdout == want,
          r.stdout + "\n--- want\n" + want)
    r = gen_text("syncolon-os", ["--class", "syncolon"] + base + ["--outshapes"])
    check("--outshapes refuses a selector holding `:`",
          r.returncode != 0 and "outshapes: outlet 0 sends the selector `a:b`, which the line cannot hold" in r.stdout,
          r.stdout)
    check("outshape_atoms: runs of f, s and n with their counts, a constant on its own, joined by `+`; `-` for none",
          g.outshape_atoms(["f", "f", "s", "cfoo", "f", "n", "n"]) == "f2+s1+cfoo+f1+n2" and g.outshape_atoms([]) == "-",
          g.outshape_atoms(["f", "f", "s", "cfoo", "f", "n", "n"]))
    check("LATER_KEYS: `outshapes` is format 16", g.LATER_KEYS["outshapes"] == 16)
    for cls, opts, notes, lines in (
            ("synecho", ["--outshapes"], [], ["outshapes          0=bang:-,(s):-\n"]),
            ("synecho", ["--outshapes", "--symatoms"], [],
             ["symatoms           symbol=0\n", "outshapes          0=bang:-,(s):-\n"]),
            ("synecho", ["--symatoms"],
             ["symatoms `symbol`: not admitted: `symbol x` into `synecho `: it sends `x` from outlet 0"], []),
            ("synmade", ["--outshapes"], [], ["outshapes          0=(n):-\n"]),
            ("synmade", ["--outshapes", "--symatoms"],
             ["symatoms `symbol`: not admitted: `symbol x` into `synmade `: it sends `x_m` from outlet 0, no shape of "
              "its `outshapes` entry"], ["outshapes          0=(n):-\n"])):
        plain = gen_text(cls, ["--class", cls] + base)
        r = gen_text(cls + "-" + "-".join(opts), ["--class", cls] + base + opts)
        fmt = "%-19s%d\n" % ("format", g.OUTSHAPES_SEL_FORMAT) if any("outshapes" in ln for ln in lines) else ""
        want = "".join("externals: %s: %s\n" % (cls, n) for n in notes) + fmt + plain.stdout + "".join(lines)
        check("--outshapes: %s %s, the selector it was given `(s)`, one it makes `(n)`, format %d"
              % (cls, " ".join(opts), g.OUTSHAPES_SEL_FORMAT),
              plain.returncode == 0 and r.returncode == 0 and r.stdout == want, r.stdout + "\n--- want\n" + want)
    # names past atom 0 (format 18): synfun's `anything` slot probed under `x`, renamed, so its echo is `s`, and its
    # `list` and `anything` slots `*`; with `--symatoms` alone (no `outshapes` line) neither slot is admitted
    plain = gen_text("synfun", ["--class", "synfun"] + base)
    r = gen_text("synfun-os-sa", ["--class", "synfun"] + base + ["--outshapes", "--symatoms"])
    lines = ["symatoms           symbol=0 list=* anything=*\n", "outshapes          0=list:f2,list:f1+s1\n"]
    want = "%-19s%d\n" % ("format", g.SYMATOMS_ALL_FORMAT) + plain.stdout + "".join(lines)
    check("--outshapes --symatoms: synfun as listfunnel, `list=* anything=*`, `0=list:f2,list:f1+s1`, format 18",
          plain.returncode == 0 and r.returncode == 0 and r.stdout == want and g.SYMATOMS_ALL_FORMAT == 18,
          r.stdout + "\n--- want\n" + want)
    r = gen_text("synfun-sa", ["--class", "synfun"] + base + ["--symatoms"])
    check("--symatoms alone: synfun's slots send a name, so none is admitted and no `list` slot is measured",
          r.returncode == 0 and "symatoms   " not in r.stdout and "symatoms `list`" not in r.stdout
          and "symatoms `symbol`: not admitted" in r.stdout and "symatoms `anything`: not admitted" in r.stdout,
          r.stdout)
    check("symatoms_star_probes: a name at each atom of the short list and names at all three; none for `symbol`",
          g.symatoms_star_probes("list", ["list"]) == ["list 1 x 3", "list 1 2 x", "list x y z"]
          and g.symatoms_star_probes("anything", ["anything"]) == ["x y 2", "x 1 y", "x y z"]
          and g.symatoms_star_probes("anything", ["anything", "x"]) == ["y z 2", "y 1 z", "y z u"]
          and g.symatoms_star_probes("symbol", ["symbol"]) == [],
          g.symatoms_star_probes("anything", ["anything", "x"]))
    check("desc_text: a `symatoms` entry `<slot>=*` is format 18, `<slot>=0` alone format 15",
          g.desc_text([("class", "c"), ("symatoms", "symbol=0 list=*")]).startswith("format             18\n")
          and g.desc_text([("class", "c"), ("symatoms", "symbol=0")]).startswith("format             15\n"))
    check("outshape_fits: a set of given names, each fitting an `s` atom",
          g.outshape_fits("list:f1+s1", "list", ["1", "y"], {"x", "y"})
          and not g.outshape_fits("list:f1+s1", "list", ["1", "z"], {"x", "y"}))
    check("outshape_fits: a constant selector, the given name as `(s)`, the atom runs by type; `(n)` and `n` fit nothing",
          g.outshape_fits("bang:-", "bang", [], "x") and g.outshape_fits("(s):-", "x", [], "x")
          and not g.outshape_fits("(s):-", "y", [], "x") and not g.outshape_fits("(s):-", "x", ["1"], "x")
          and g.outshape_fits("tag:s1+ck+f1", "tag", ["x", "k", "1"], "x")
          and not g.outshape_fits("tag:s1+ck+f1", "tag", ["y", "k", "1"], "x")
          and not g.outshape_fits("(n):-", "x_m", [], "x") and not g.outshape_fits("made:n1", "made", ["x_m"], "x"))
    rows = [["d", "heap_hi 256"], ["emit", "0", "0", "2", "x"], ["msg", "ok"], ["d", "heap_hi 272"]]
    check("symatoms_fits: a message out of an outlet with shapes keeps to the call when a shape fits it, a heap that "
          "grows by no more than the slack",
          g.symatoms_fits(rows, ["c:anything"], {0: ["bang:-", "(s):-"]}, "x", 256) is None
          and g.symatoms_fits(rows, ["c:anything"], {0: ["bang:-", "(s):-"]}, "x") == "it takes heap (256 -> 272 bytes)"
          and g.symatoms_fits(rows, ["c:anything"], {0: ["bang:-"]}, "x", 256)
          == "it sends `x` from outlet 0, no shape of its `outshapes` entry"
          and g.symatoms_fits(rows, ["c:anything"], {1: ["(s):-"]}, "x", 256) == "it sends `x` from outlet 0",
          g.symatoms_fits(rows, ["c:anything"], {0: ["bang:-", "(s):-"]}, "x", 256))
    d = os.path.join(w, "manifest-outshapes")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "outshapes lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: an `outshapes` line lists its class", head["outshapes"] == ["lrshift~"], head)


# Synthetic classes of the `echoparts` measurement: synbrk sends as ELSE's break does, its message cut before each name
# that starts with its creation symbol, each part under its first atom (one of no atom under `list` not sent); synprt
# the same parts under a selector of its own, `part`.
SYNBRK = r'''#include "m_pd.h"
#include <string.h>
static t_class *synbrk_class, *synprt_class;
typedef struct _synbrk { t_object x_obj; t_symbol *x_arg; int x_own; } t_synbrk;
static int synbrk_cuts(t_synbrk *x, t_symbol *s)
{
    return x->x_arg != &s_ && !strncmp(s->s_name, x->x_arg->s_name, strlen(x->x_arg->s_name));
}
static void synbrk_out(t_synbrk *x, t_symbol *s, int argc, t_atom *argv)
{
    outlet_anything(x->x_obj.ob_outlet, x->x_own ? gensym("part") : s, argc, argv);
}
static void synbrk_float(t_synbrk *x, t_float f) { outlet_float(x->x_obj.ob_outlet, f); }
static void synbrk_symbol(t_synbrk *x, t_symbol *s)
{
    if (synbrk_cuts(x, s)) synbrk_out(x, s, 0, 0); else outlet_symbol(x->x_obj.ob_outlet, s);
}
static void synbrk_anything(t_synbrk *x, t_symbol *s, int argc, t_atom *argv)
{
    int i = 0, j;
    for (;;) {
        for (j = i; j < argc && !(argv[j].a_type == A_SYMBOL && synbrk_cuts(x, argv[j].a_w.w_symbol)); j++) ;
        if (i || j || !argc || s != &s_list) synbrk_out(x, s, j - i, argv + i);
        if (j >= argc) return;
        s = argv[j].a_w.w_symbol;
        i = j + 1;
    }
}
static void *synbrk_make(t_class *c, t_symbol *s, int own)
{
    t_synbrk *x = (t_synbrk *)pd_new(c);
    x->x_arg = s;
    x->x_own = own;
    outlet_new(&x->x_obj, &s_anything);
    return x;
}
static void *synbrk_new(t_symbol *s) { return synbrk_make(synbrk_class, s, 0); }
static void *synprt_new(t_symbol *s) { return synbrk_make(synprt_class, s, 1); }
static t_class *synbrk_class_new(const char *name, t_newmethod make)
{
    t_class *c = class_new(gensym(name), make, 0, sizeof(t_synbrk), 0, A_DEFSYMBOL, 0);
    class_addfloat(c, synbrk_float);
    class_addsymbol(c, synbrk_symbol);
    class_addanything(c, synbrk_anything);
    return c;
}
void synbrk_setup(void)
{
    synbrk_class = synbrk_class_new("synbrk", (t_newmethod)synbrk_new);
    synprt_class = synbrk_class_new("synprt", (t_newmethod)synprt_new);
}
'''


def test_echoparts():
    """`--echoparts` (a manifest's `echoparts` line) names each outlet whose every message is a part of its call's
    (`measure_echoparts`), format 19: synbrk, as ELSE's break, gives `echoparts 0`, keeps its outlet's `c:list1` over
    creation symbols that cut a probe, and with `--symatoms` admits names at every atom of its `anything` slot; synprt,
    whose parts go out under another selector, gets no line, a note naming the message, and no slot. Refused beside
    `--outshapes`; `is_echo_part`, `message_words` and `symatoms_default_probes`; a manifest's `echoparts` line lists
    its class, whose `outprobes` lines it admits."""
    w = work_dir()
    path = os.path.join(w, "synbrk.c")
    with open(path, "w") as f:
        f.write(SYNBRK)
    base = ["--setup", "synbrk_setup", "--src", path]
    vecs = ["--args", "", "--args", "x", "--args", "xy"]
    probes = ["--outprobe", "y 1 x 2 xa 3 b;x;1 x;x x", "--outprobe", "list 1 2 x 3;x 3"]
    plain = gen_text("synbrk", ["--class", "synbrk"] + base)
    r = gen_text("synbrk-ep", ["--class", "synbrk"] + base + vecs + probes + ["--echoparts", "--symatoms"])
    want = ("%-19s19\n" % "format" + plain.stdout
            + "symatoms           symbol=0 anything=*\nechoparts          0\n")
    check("--echoparts --symatoms: synbrk as break, `echoparts 0`, `symbol=0 anything=*`, `c:list1`, format 19",
          plain.returncode == 0 and r.returncode == 0 and r.stdout == want and "c:list1\n" in plain.stdout
          and g.LATER_KEYS["echoparts"] == 19, r.stdout + "\n--- want\n" + want)
    r = gen_text("synprt-ep", ["--class", "synprt"] + base + vecs + probes + ["--echoparts", "--symatoms"])
    check("--echoparts: synprt sends its parts under `part`: no line, a note naming the message, no slot admitted",
          r.returncode == 0 and "\nechoparts   " not in r.stdout and "\nsymatoms   " not in r.stdout
          and "echoparts: outlet 0 sends no part of the message: `" in r.stdout and "it sends `part" in r.stdout
          and "symatoms `anything`: not admitted" in r.stdout, r.stdout)
    r = gen_text("synbrk-both", ["--class", "synbrk"] + base + ["--echoparts", "--outshapes"])
    check("--echoparts beside --outshapes is refused",
          r.returncode != 0 and "lists it under both `outshapes` and `echoparts`" in r.stdout, r.stdout)
    words = g.message_words("list 1 2 -b x 3")
    s, n = lambda *a: [("s", x) for x in a], lambda *a: [("f", x) for x in a]
    fits = [("list", n("1", "2")), ("-b", []), ("-b", s("x") + n("3")), ("x", n("3")),
            ("list", n("1", "2") + s("-b", "x") + n("3"))]
    bad = [("list", n("1")), ("list", n("1", "3")), ("-b", n("3")), ("part", n("3")), ("x", []), ("-b", n("x")),
           ("1", n("2"))]
    check("is_echo_part: a run from a name to a name or the end, with its floats, and nothing else",
          all(g.is_echo_part(words, *p) for p in fits) and not any(g.is_echo_part(words, *p) for p in bad),
          [p for p in fits if not g.is_echo_part(words, *p)] + [p for p in bad if g.is_echo_part(words, *p)])
    check("message_words: a list of one atom is that atom's `float` or `symbol` message",
          g.message_words("list 5") == s("float") + n("5") and g.message_words("list x") == s("symbol", "x")
          and g.message_words("bang") == s("bang"), g.message_words("list 5"))
    check("symatoms_default_probes: each message Pd's defaults hand to `anything`, none for a class with `list`",
          g.symatoms_default_probes(["float", "anything"])
          == (["bang", "list", "list 1 2 3"], ["symbol x", "list x", "list x 1"])
          and g.symatoms_default_probes(["bang", "symbol", "anything"])
          == (["float 5", "list 5", "list 1 2 3"], ["list x 1"])
          and g.symatoms_default_probes(["list", "anything"]) == ([], [])
          and g.symatoms_default_probes(["float"]) == ([], []))
    d = os.path.join(w, "manifest-echoparts")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "echoparts lrshift~\noutprobes lrshift~ list 1 x;x\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: an `echoparts` line lists its class and admits its `outprobes`",
          head["echoparts"] == ["lrshift~"] and head["outprobes"] == {"lrshift~": [("list", ["1 x", "x"])]}, head)


# Synthetic classes that keep the last message they got: synkep sends it on every call, a bang among them, and nothing
# before the first (as ELSE's hot, with one inlet), synlat from its clock (as ELSE's limit), synkup, as synkep, with an
# atom of its own after it.
SYNKEP = r'''#include "m_pd.h"
static t_class *synkep_class, *synlat_class, *synkup_class;
typedef struct _synkep { t_object x_obj; t_symbol *x_sel; int x_n, x_more; t_atom x_v[70]; t_clock *x_clock; } t_synkep;
static void synkep_out(t_synkep *x)
{
    if (x->x_sel) outlet_anything(x->x_obj.ob_outlet, x->x_sel, x->x_n + x->x_more, x->x_v);
}
static void synkep_go(t_synkep *x) { if (x->x_clock) clock_delay(x->x_clock, 10); else synkep_out(x); }
static void synkep_keep(t_synkep *x, t_symbol *s, int argc, t_atom *argv)
{
    int i;
    x->x_sel = s;
    x->x_n = argc;
    for (i = 0; i < argc; i++) x->x_v[i] = argv[i];
    SETFLOAT(x->x_v + argc, 9);
    synkep_go(x);
}
static void synkep_list(t_synkep *x, t_symbol *s, int argc, t_atom *argv)
{
    if (!argc && x->x_clock) synkep_keep(x, &s_bang, 0, 0);
    else if (!argc) synkep_go(x);
    else synkep_keep(x, argc > 1 ? &s_list : argv->a_type == A_FLOAT ? &s_float : &s_symbol, argc, argv);
}
static void *synkep_make(t_class *c, int more, int clock)
{
    t_synkep *x = (t_synkep *)pd_new(c);
    x->x_more = more;
    if (clock) x->x_clock = clock_new(x, (t_method)synkep_out);
    outlet_new(&x->x_obj, &s_anything);
    return x;
}
static void *synkep_new(void) { return synkep_make(synkep_class, 0, 0); }
static void *synlat_new(void) { return synkep_make(synlat_class, 0, 1); }
static void *synkup_new(void) { return synkep_make(synkup_class, 1, 0); }
static t_class *synkep_class_new(const char *name, t_newmethod make)
{
    t_class *c = class_new(gensym(name), make, 0, sizeof(t_synkep), 0, 0);
    class_addlist(c, synkep_list);
    class_addanything(c, synkep_keep);
    return c;
}
void synkep_setup(void)
{
    synkep_class = synkep_class_new("synkep", (t_newmethod)synkep_new);
    synlat_class = synkep_class_new("synlat", (t_newmethod)synlat_new);
    synkup_class = synkep_class_new("synkup", (t_newmethod)synkup_new);
}
'''


def test_stored():
    """`--stored` (a manifest's `stored` line) says when a class sends the message it kept (`measure_stored`), format 20:
    synkep `call 0=0`, synlat `clock 0=0 bang`, each with names at every atom of its slots; synkup, whose message has an
    atom more, gets neither line and a note naming the message. `kept_message` and `stored_misfit`; a manifest's
    `stored` line lists its class."""
    w = work_dir()
    path = os.path.join(w, "synkep.c")
    with open(path, "w") as f:
        f.write(SYNKEP)
    base = ["--setup", "synkep_setup", "--src", path]
    for name, line in (("synkep", "call 0=0"), ("synlat", "clock 0=0 bang")):
        plain = gen_text(name, ["--class", name] + base)
        r = gen_text(name + "-st", ["--class", name] + base + ["--stored"])
        want = ("%-19s20\n" % "format" + plain.stdout
                + "symatoms           list=* anything=*\nstored             %s\n" % line)
        check("--stored: %s, `%s`, a name at every atom, format 20" % (name, line),
              plain.returncode == 0 and r.returncode == 0 and r.stdout == want and g.LATER_KEYS["stored"] == 20,
              r.stdout + "\n--- want\n" + want)
    r = gen_text("synkup-st", ["--class", "synkup"] + base + ["--stored"])
    check("--stored: synkup sends an atom more than it kept: no line, no slot, a note naming the message",
          r.returncode == 0 and "\nstored   " not in r.stdout and "\nsymatoms   " not in r.stdout
          and "stored: no line gives what it sends: `synkup " in r.stdout, r.stdout)
    s, n = lambda *a: [("s", x) for x in a], lambda *a: [("f", x) for x in a]
    keeps = [("list", False, None), ("list", True, ("bang", [])), ("bang x", True, ("bang", [])),
             ("list 5", False, ("float", n("5"))), ("list a", False, ("symbol", s("a"))),
             ("list 1 a", False, ("list", n("1") + s("a"))), ("x 1", False, ("x", n("1")))]
    sets = [("set", None), ("set 5", ("float", n("5"))), ("set list 5", ("list", n("5"))), ("set float 5", ("float", n(None))),
            ("set u 9", ("u", n("9"))), ("set bang", ("bang", [])), ("set symbol v", ("symbol", s("v")))]
    check("kept_message: Pd's defaults, and after `set` the message as it is spelt",
          all(g.kept_message(t, b, False) == k for t, b, k in keeps)
          and all(g.kept_message(t, False, True) == k for t, k in sets)
          and g.kept_message("set 5", False, False) == ("set", n("5")),
          [(t, g.kept_message(t, b, False)) for t, b, _ in keeps] + [(t, g.kept_message(t, False, True)) for t, _ in sets])
    first = [("msg", 0, "bang", [(0, "float", n("0"))])]
    check("stored_misfit: an inlet that kept nothing sends the float 0 with `zero` alone, and the event is named",
          g.stored_misfit(first, False, {0: 0}, False, False, True) is None
          and g.stored_misfit(first, False, {0: 0}, False, False, False)[0] == 0,
          g.stored_misfit(first, False, {0: 0}, False, False, False))
    d = os.path.join(w, "manifest-stored")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "stored lrshift~\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `stored` line lists its class", head["stored"] == ["lrshift~"], head)


# Synthetic classes that send on the message they are given whole: synrnd (as ELSE's robin) from as many outlets as its
# creation float says, two at least, each in turn; synrnx the same, its last outlet of four or more under a selector of its own;
# synchg (as ELSE's changed) from outlet 0 when it differs from the one before and else from outlet 1, a bang sending the one
# before, a message into the right inlet kept and not sent; synchx the same, its right inlet's messages sent.
SYNRND = r'''#include "m_pd.h"
static t_class *synrnd_class, *synrnx_class, *synchg_class, *synchx_class, *synchg_p_class;
typedef struct _synrnd { t_object x_obj; int x_n, x_at, x_own; t_outlet *x_out[8]; } t_synrnd;
static void synrnd_anything(t_synrnd *x, t_symbol *s, int argc, t_atom *argv)
{
    int o = x->x_at;
    x->x_at = (o + 1) % x->x_n;
    outlet_anything(x->x_out[o], x->x_own && o > 2 && o == x->x_n - 1 ? gensym("own") : s, argc, argv);
}
static void *synrnd_make(t_class *c, t_floatarg f, int own)
{
    t_synrnd *x = (t_synrnd *)pd_new(c);
    int i;
    x->x_n = f < 2 ? 2 : f > 8 ? 8 : (int)f;
    x->x_own = own;
    for (i = 0; i < x->x_n; i++) x->x_out[i] = outlet_new(&x->x_obj, &s_anything);
    return x;
}
static void *synrnd_new(t_floatarg f) { return synrnd_make(synrnd_class, f, 0); }
static void *synrnx_new(t_floatarg f) { return synrnd_make(synrnx_class, f, 1); }
struct _synchg;
typedef struct _synchg_p { t_pd p_pd; struct _synchg *p_owner; } t_synchg_p;
typedef struct _synchg { t_object x_obj; t_synchg_p x_in; int x_right, x_n; t_symbol *x_sel; t_atom x_v[70]; t_outlet *x_out[2]; } t_synchg;
static void synchg_keep(t_synchg *x, t_symbol *s, int argc, t_atom *argv)
{
    int i;
    x->x_sel = s;
    x->x_n = argc;
    for (i = 0; i < argc; i++) x->x_v[i] = argv[i];
}
static void synchg_bang(t_synchg *x) { outlet_anything(x->x_out[0], x->x_sel, x->x_n, x->x_v); }
static void synchg_anything(t_synchg *x, t_symbol *s, int argc, t_atom *argv)
{
    int i, same = s == x->x_sel && argc == x->x_n;
    for (i = 0; same && i < argc; i++)
        same = argv[i].a_type == x->x_v[i].a_type && (argv[i].a_type == A_FLOAT ?
            argv[i].a_w.w_float == x->x_v[i].a_w.w_float : argv[i].a_w.w_symbol == x->x_v[i].a_w.w_symbol);
    synchg_keep(x, s, argc, argv);
    outlet_anything(x->x_out[same], s, argc, argv);
}
static void synchg_p_anything(t_synchg_p *p, t_symbol *s, int argc, t_atom *argv)
{
    synchg_keep(p->p_owner, s, argc, argv);
    if (p->p_owner->x_right) synchg_bang(p->p_owner);
}
static void *synchg_make(t_class *c, int argc, t_atom *argv, int right)
{
    t_synchg *x = (t_synchg *)pd_new(c);
    x->x_in.p_pd = synchg_p_class;
    x->x_in.p_owner = x;
    x->x_right = right;
    if (!argc) synchg_keep(x, &s_, 0, 0);
    else if (argv->a_type == A_SYMBOL) synchg_keep(x, argv->a_w.w_symbol, argc - 1, argv + 1);
    else synchg_keep(x, argc > 1 ? &s_list : &s_float, argc, argv);
    inlet_new(&x->x_obj, &x->x_in.p_pd, 0, 0);
    x->x_out[0] = outlet_new(&x->x_obj, &s_list);
    x->x_out[1] = outlet_new(&x->x_obj, &s_bang);
    return x;
}
static void *synchg_new(t_symbol *s, int argc, t_atom *argv) { return synchg_make(synchg_class, argc, argv, 0); }
static void *synchx_new(t_symbol *s, int argc, t_atom *argv) { return synchg_make(synchx_class, argc, argv, 1); }
void synrnd_setup(void)
{
    int i;
    synrnd_class = class_new(gensym("synrnd"), (t_newmethod)synrnd_new, 0, sizeof(t_synrnd), 0, A_DEFFLOAT, 0);
    synrnx_class = class_new(gensym("synrnx"), (t_newmethod)synrnx_new, 0, sizeof(t_synrnd), 0, A_DEFFLOAT, 0);
    class_addanything(synrnd_class, synrnd_anything);
    class_addanything(synrnx_class, synrnd_anything);
    synchg_p_class = class_new(gensym("synchg p"), 0, 0, sizeof(t_synchg_p), CLASS_PD, 0);
    class_addanything(synchg_p_class, synchg_p_anything);
    synchg_class = class_new(gensym("synchg"), (t_newmethod)synchg_new, 0, sizeof(t_synchg), 0, A_GIMME, 0);
    synchx_class = class_new(gensym("synchx"), (t_newmethod)synchx_new, 0, sizeof(t_synchg), 0, A_GIMME, 0);
    for (i = 0; i < 2; i++) {
        class_addbang(i ? synchx_class : synchg_class, synchg_bang);
        class_addanything(i ? synchx_class : synchg_class, synchg_anything);
    }
}
'''


def test_echo_whole():
    """Classes that send on the message they are given whole, format 21: synrnd, as ELSE's robin, `echoparts * whole` over
    its `letshapes` rows; synrnx, one outlet of whose rows sends another selector, no line; synchg, as ELSE's changed,
    `echoparts 1 whole` and `stored bang 0=0,0=1 args`; synchx, whose right inlet sends, no `stored` line. The models'
    helpers, and what may stand beside a `stored` line."""
    w = work_dir()
    path = os.path.join(w, "synrnd.c")
    with open(path, "w") as f:
        f.write(SYNRND)
    base = ["--setup", "synrnd_setup", "--src", path]
    for name in ("synrnd", "synrnx"):
        args = ["--class", name] + base + ["--letvalues", "--letshapes"]
        plain = gen_text(name, args)
        r = gen_text(name + "-ep", args + ["--echoparts", "--symatoms"])
        tail = "symatoms           anything=*\nechoparts          * whole\n" if name == "synrnd" else ""
        want = plain.stdout.replace("%-19s12\n" % "format", "%-19s21\n" % "format") + tail
        if name == "synrnd":
            check("--echoparts: synrnd, `* whole` over its rows of 2 to 8 outlets, format 21",
                  plain.returncode == 0 and r.returncode == 0 and "; arg0=8 in c out " in plain.stdout and r.stdout == want,
                  r.stdout + "\n--- want\n" + want)
        else:
            check("--echoparts: synrnx, one outlet of whose rows sends no part: no line, a note naming the row, no slot",
                  r.returncode == 0 and "\nechoparts   " not in r.stdout and "\nsymatoms   " not in r.stdout
                  and re.search(r"echoparts: outlet 3 sends no part of the message: `.*` into `synrnx 4`: it sends `own",
                                r.stdout), r.stdout)
    vecs = [a for v in ("", "5", "foo", "foo 1", "1 2", "1 a 2") for a in ("--args", v)]
    plain = gen_text("synchg", ["--class", "synchg"] + base + vecs)
    r = gen_text("synchg-st", ["--class", "synchg"] + base + vecs + ["--echoparts", "--stored"])
    note = [ln for ln in r.stdout.splitlines() if ln.startswith("externals: synchg: echoparts: outlet 0 sends no part")]
    got = "".join(ln + "\n" for ln in r.stdout.splitlines() if ln not in note)
    want = ("%-19s21\n" % "format" + plain.stdout
            + "symatoms           anything=*\nechoparts          1 whole\nstored             bang 0=0,0=1 args\n")
    check("--echoparts --stored: synchg, `1 whole` and `bang 0=0,0=1 args`, a note for the outlet its bang sends from",
          plain.returncode == 0 and r.returncode == 0 and len(note) == 1 and got == want, r.stdout + "\n--- want\n" + want)
    r = gen_text("synchx-st", ["--class", "synchx"] + base + vecs + ["--echoparts", "--stored"])
    check("--stored: synchx sends a message into its right inlet: no line, a note naming the message",
          r.returncode == 0 and "\nstored   " not in r.stdout and "\nsymatoms   " not in r.stdout
          and re.search(r"stored: no line gives what it sends: `synchx .*`: `.*` into inlet 1: it sends", r.stdout), r.stdout)
    with open(os.path.join(w, "synkep.c"), "w") as f:
        f.write(SYNKEP)
    r = gen_text("synkep-both", ["--class", "synkep", "--setup", "synkep_setup", "--src", os.path.join(w, "synkep.c"),
                                 "--stored", "--echoparts"])
    check("--stored beside --echoparts is refused for a class with a `list` method", r.returncode != 0
          and "lists it under `stored` beside `outshapes` or `symatoms`, or beside `echoparts` with" in r.stdout, r.stdout)
    s, n = lambda *a: [("s", x) for x in a], lambda *a: [("f", x) for x in a]
    keeps = [("bang", ["bang"], None), ("list", ["bang"], None), ("bang", [], ("bang", [])), ("list", [], ("list", [])),
             ("list 5", ["bang"], ("list", n("5"))), ("symbol a", [], ("symbol", s("a"))), ("x 1 b", [], ("x", n("1") + s("b")))]
    made = [("", ("", [])), ("5", ("float", n("5"))), ("foo", ("foo", [])), ("foo 1", ("foo", n("1"))),
            ("1 a", ("list", n("1") + s("a")))]
    check("kept_whole and created_message: the message as Pd's defaults hand it on, and as creation atoms spell it",
          all(g.kept_whole(t, m) == k for t, m, k in keeps) and all(g.created_message(v) == k for v, k in made),
          [(t, m, g.kept_whole(t, m)) for t, m, _ in keeps] + [(v, g.created_message(v)) for v, _ in made])
    ms = {0: ["bang", "anything"], 1: ["anything"]}
    five, six = ("float", n("5")), ("float", n("6"))
    ok = [("msg", 0, "bang", [(0,) + five]), ("msg", 0, "float 6", [(0,) + six]), ("msg", 0, "float 6", [(1,) + six]),
          ("msg", 1, "bang", []), ("msg", 0, "list", [(0, "bang", [])])]
    bad = [[("msg", 0, "bang", [])], [("msg", 0, "bang", [(1,) + five])], [("msg", 0, "float 6", [(0,) + five])],
           [("msg", 0, "float 6", [(0,) + six, (1,) + six])], [("msg", 1, "float 6", [(0,) + six])]]
    fit = lambda ev, args=True: g.stored_bang_misfit(ev, "5", ms, args, {0}, {1})
    check("stored_bang_misfit: a bang sends what was kept last, a message itself once or nothing, the right inlet nothing",
          fit(ok) is None and all((fit(ev) or [None])[0] == 0 for ev in bad) and fit(ok, False)[0] == 0
          and fit([("msg", 0, "bang", [])], False) is None, [fit(ok)] + [fit(ev) for ev in bad])
    check("message_forms and is_echo_whole: a list of one atom or none as spelt or as what it stands for, whole",
          [len(g.message_forms(t)) for t in ("list 5", "list", "list 1 2", "x 5")] == [2, 2, 1, 1]
          and g.is_echo_whole(g.message_forms("list 5"), "list", n("5")) and g.is_echo_whole(g.message_forms("list 5"), *five)
          and g.is_echo_whole(g.message_forms("list"), "bang", [])
          and not g.is_echo_whole(g.message_forms("x 5 y"), "x", n("5")), g.message_forms("list 5"))
    check("message_forms: a bang, a float or a symbol the class has no method for is its `list` too, for a class with one",
          [g.message_forms(t, ["list", "anything"])[1:] for t in ("bang", "float 5", "symbol a", "list 5", "x 5")]
          == [[s("list")], [s("list") + n("5")], [s("list", "a")], [s("float") + n("5")], []]
          and g.message_forms("float 5", ["float", "list"]) == g.message_forms("float 5", ["anything"])
          == g.message_forms("float 5"), [g.message_forms(t, ["list"]) for t in ("bang", "float 5", "symbol a")])
    check("echo_outlets: `*` is every outlet, none for no line",
          [g.echo_outlets(v, ["c", "c", "c"]) for v in ("* whole", "0 2 whole", "1", "", None)]
          == [{0, 1, 2}, {0, 2}, {1}, set(), set()], g.echo_outlets("* whole", ["c"]))


# Synthetic classes as ELSE's routeall: a `list` and an `anything` method, a message sent on whole from outlet 0 when its first
# atom, or its selector, is the creation atom, and else from outlet 1; synrto sends an `anything` message from outlet 1 under
# a selector of its own.
SYNRTA = r'''#include "m_pd.h"
static t_class *synrta_class, *synrto_class;
typedef struct _synrta { t_object x_obj; t_atom x_a; int x_own; t_outlet *x_out[2]; } t_synrta;
static int synrta_miss(t_synrta *x, t_atom *a)
{
    return a->a_type != x->x_a.a_type || (a->a_type == A_FLOAT ? a->a_w.w_float != x->x_a.a_w.w_float :
        a->a_w.w_symbol != x->x_a.a_w.w_symbol);
}
static void synrta_list(t_synrta *x, t_symbol *s, int argc, t_atom *argv)
{
    if (!argc) { outlet_bang(x->x_out[1]); return; }
    outlet_list(x->x_out[synrta_miss(x, argv)], &s_list, argc, argv);
}
static void synrta_anything(t_synrta *x, t_symbol *s, int argc, t_atom *argv)
{
    t_atom a;
    int miss;
    SETSYMBOL(&a, s);
    miss = synrta_miss(x, &a);
    outlet_anything(x->x_out[miss], miss && x->x_own ? gensym("own") : s, argc, argv);
}
static void *synrta_make(t_class *c, int argc, t_atom *argv, int own)
{
    t_synrta *x = (t_synrta *)pd_new(c);
    if (argc) x->x_a = *argv;
    else SETFLOAT(&x->x_a, 0);
    x->x_own = own;
    x->x_out[0] = outlet_new(&x->x_obj, &s_anything);
    x->x_out[1] = outlet_new(&x->x_obj, &s_anything);
    return x;
}
static void *synrta_new(t_symbol *s, int argc, t_atom *argv) { return synrta_make(synrta_class, argc, argv, 0); }
static void *synrto_new(t_symbol *s, int argc, t_atom *argv) { return synrta_make(synrto_class, argc, argv, 1); }
void synrta_setup(void)
{
    synrta_class = class_new(gensym("synrta"), (t_newmethod)synrta_new, 0, sizeof(t_synrta), 0, A_GIMME, 0);
    class_addlist(synrta_class, synrta_list);
    class_addanything(synrta_class, synrta_anything);
    synrto_class = class_new(gensym("synrto"), (t_newmethod)synrto_new, 0, sizeof(t_synrta), 0, A_GIMME, 0);
    class_addlist(synrto_class, synrta_list);
    class_addanything(synrto_class, synrta_anything);
}
'''


def test_echo_list():
    """`--echoparts` beside `--listsends`, format 23: synrta, as ELSE's routeall, has the rule of its float lists and
    `echoparts 0 1 whole`, a float's, a symbol's and a bang's message sent on as its `list` method got it; synrto, whose
    outlet 1 sends another selector, is refused, the rule standing for that outlet's lists alone."""
    w = work_dir()
    path = os.path.join(w, "synrta.c")
    with open(path, "w") as f:
        f.write(SYNRTA)
    base = ["--setup", "synrta_setup", "--src", path, "--listsends"] + [a for v in ("", "1", "x") for a in ("--args", v)]
    plain = gen_text("synrta", ["--class", "synrta"] + base)
    r = gen_text("synrta-el", ["--class", "synrta"] + base + ["--echoparts", "--symatoms"])
    want = (plain.stdout.replace("%-19s13\n" % "format", "%-19s23\n" % "format")
            .replace("%-19sc:anything c:list1\n" % "outlets", "%-19sc:list1 c:list1\n" % "outlets")
            + "symatoms           list=* anything=*\nechoparts          0 1 whole\n")
    check("--echoparts --listsends: synrta, its `list=one:0|1` rule and `echoparts 0 1 whole`, format 23, each outlet's "
          "one-atom token kept, the rest as without the flags",
          plain.returncode == 0 and r.returncode == 0 and "\nlistsends          list=one:0|1" in plain.stdout
          and r.stdout == want, r.stdout + "\n--- want\n" + want)
    r = gen_text("synrto-el", ["--class", "synrto"] + base + ["--echoparts", "--symatoms"])
    check("--echoparts --listsends: synrto, one outlet of which sends another selector, is refused naming the value",
          r.returncode != 0 and "whose value `0 whole` is not every outlet, `whole`" in r.stdout, r.stdout)


# A synthetic class shaped as ELSE's factor: a float n sends a float for 1, a list of n ones for 2..30 and nothing
# else, so that the `sends` probes (SEND_FLOATS, SEND_STREAM) reach only the float.
SYNFAC = r'''#include "m_pd.h"
static t_class *synfac_class;
typedef struct _synfac { t_object x_obj; } t_synfac;
static void synfac_float(t_synfac *x, t_floatarg f)
{
    t_atom av[30];
    int k, n = (int)f;
    if (n == 1) { outlet_float(x->x_obj.ob_outlet, 1); return; }
    if (n < 2 || n > 30) return;
    for (k = 0; k < n; k++) SETFLOAT(av + k, 1);
    outlet_list(x->x_obj.ob_outlet, &s_list, n, av);
}
static void *synfac_new(void)
{
    t_synfac *x = (t_synfac *)pd_new(synfac_class);
    outlet_new(&x->x_obj, 0);
    return x;
}
void synfac_setup(void)
{
    synfac_class = class_new(gensym("synfac"), (t_newmethod)synfac_new, 0, sizeof(t_synfac), 0, 0);
    class_addfloat(synfac_class, synfac_float);
}
'''


def test_outprobes():
    """`outshapes` with a manifest's `outprobes` messages and inside a `letshapes` row: synfac's `sends` probes reach
    only `float:f1`, its `--outprobe 'float 2;3'` (an `outprobes` line) adds `list:f2` and `list:f3` after it, every
    other line as without; synrt's rows each get `outshapes` after their `sends`, measured at the row's points with the
    row's inlet values (a float to every outlet), the class's own line at its lines' lets. `read_manifest` reads an
    `outprobes` line as `msgheap` and exits on one naming a class no `outshapes` line lists."""
    w = work_dir()
    paths = {}
    for stem, text in (("synfac", SYNFAC), ("synrt", SYNRT)):
        paths[stem] = os.path.join(w, stem + ".c")
        with open(paths[stem], "w") as f:
            f.write(text)
    fac = ["--class", "synfac", "--setup", "synfac_setup", "--src", paths["synfac"], "--outshapes"]
    plain = gen_text("synfac-os", fac)
    r = gen_text("synfac-op", fac + ["--outprobe", "float 2;3"])
    check("--outprobe: synfac's sends probes give `0=float:f1`, the probes add `list:f2,list:f3`",
          plain.returncode == 0 and r.returncode == 0 and plain.stdout.endswith("outshapes          0=float:f1\n")
          and r.stdout == plain.stdout.replace("0=float:f1\n", "0=float:f1,list:f2,list:f3\n"),
          plain.stdout + "\n---\n" + r.stdout)
    rt = ["--class", "synrt", "--setup", "synrt_setup", "--src", paths["synrt"], "--letvalues", "--letshapes"]
    plain = gen_text("synrt-ls-plain", rt)
    r = gen_text("synrt-ls-os", rt + ["--outshapes"])
    rows = [(" sends float=0:1,1:1 list=0:1,1:1", " outshapes 0=float:f1 1=float:f1"),
            (" sends float=0:1,1:1,2:1 list=0:1,1:1,2:1", " outshapes 0=float:f1 1=float:f1 2=float:f1"),
            (" sends float=0:1,1:1,2:1,3:1 list=0:1,1:1,2:1,3:1", " outshapes 0=float:f1 1=float:f1 2=float:f1 3=float:f1")]
    want = plain.stdout.replace("format             12\n", "format             16\n")
    for s, o in rows:
        want = want.replace(s + " ;", s + o + " ;").replace(s + "\n", s + o + "\n")
    want += "outshapes          0=float:f1\n"
    check("--letshapes --outshapes: synrt's rows each with their `outshapes`, the class's line last",
          plain.returncode == 0 and r.returncode == 0 and r.stdout == want, r.stdout + "\n--- want\n" + want)
    d = os.path.join(w, "manifest-outprobes")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "lrshift~ | lrshift_tilde_setup | %s/lrshift~.c | extra/lrshift~/lrshift~.c | BSD-3 | signal | 0 | -\n" % pd
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "outshapes lrshift~\noutprobes lrshift~ float 1;2*3;-\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: an `outprobes` line gives its selector and vectors",
          head["outprobes"] == {"lrshift~": [("float", ["1", "2*3", ""])]}, head["outprobes"])
    check("outprobe_set: the lines' messages into inlet 0, `<k>*<atom>` expanded",
          g.outprobe_set(head["outprobes"]["lrshift~"])
          == ("outprobes", [(0, "float 1", "short"), (0, "float 3 3", "short"), (0, "float", "short")])
          and g.outprobe_set(None) is None, g.outprobe_set(head["outprobes"]["lrshift~"]))
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "outprobes lrshift~ float 1\n" + row)
    r = g.sh([sys.executable, "-I", "-c", "import sys; sys.path.insert(0, %r); import ext_descgen as g; "
              "g.read_manifest(%r)" % (HERE, p)])
    check("read_manifest: an `outprobes` line naming a class no `outshapes` line lists exits",
          r.returncode != 0 and "`outprobes lrshift~` names a class no `outshapes` line lists" in r.stdout, r.stdout)


# A synthetic class shaped as ELSE's xgate~: a signal inlet and outlet and a list outlet, sent from perform: a float
# above 1 opens the gate and any other closes it, and the first block after a close sends `<n> 0`, n the list's own length
# (NLIST, 2 as xgate~'s, 0 for a class that never sends one).
SYNPL = r'''#include "m_pd.h"
static t_class *synpl_class;
typedef struct _synpl { t_object x_obj; t_float x_f; int x_open, x_was; t_outlet *x_status; } t_synpl;
static t_int *synpl_perform(t_int *w)
{
    t_synpl *x = (t_synpl *)w[1];
    t_sample *in = (t_sample *)w[2], *out = (t_sample *)w[3];
    int i, n = (int)w[4];
    for (i = 0; i < n; i++) out[i] = x->x_open ? in[i] : 0;
    if (x->x_was && !x->x_open && NLIST) {
        t_atom at[NLIST ? NLIST : 1];
        for (i = 0; i < NLIST; i++) SETFLOAT(at + i, i ? 0 : NLIST);
        outlet_list(x->x_status, &s_list, NLIST, at);
    }
    x->x_was = x->x_open;
    return w + 5;
}
static void synpl_dsp(t_synpl *x, t_signal **sp)
{
    dsp_add(synpl_perform, 4, x, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n);
}
static void synpl_float(t_synpl *x, t_floatarg f) { x->x_open = f > 1; }
static void *synpl_new(void)
{
    t_synpl *x = (t_synpl *)pd_new(synpl_class);
    x->x_f = 0;
    x->x_open = x->x_was = 0;
    outlet_new(&x->x_obj, &s_signal);
    x->x_status = outlet_new(&x->x_obj, &s_list);
    return x;
}
void synpl_tilde_setup(void)
{
    synpl_class = class_new(gensym("synpl~"), (t_newmethod)synpl_new, 0, sizeof(t_synpl), 0, 0);
    class_addmethod(synpl_class, nullfn, gensym("signal"), 0);
    class_addfloat(synpl_class, (t_method)synpl_float);
    class_addmethod(synpl_class, (t_method)synpl_dsp, gensym("dsp"), A_CANT, 0);
}
'''


def test_perform_lists():
    """A signal class's list outlet that its perform routine sends from (ELSE's xgate~) is measured by
    `measure_perform_lists`: the synthetic class above, sending lists of 2 atoms, is described with `c:list2` and
    `emits_from_perform yes`; one that sends lists of 3 has `c:list3`; one that never sends is refused as before."""
    for n, want in ((2, "c:list2"), (3, "c:list3")):
        path = os.path.join(work_dir(), "synpl%d.c" % n)
        with open(path, "w") as f:
            f.write("#define NLIST %d\n" % n + SYNPL)
        r = gen_text("synpl%d" % n, ["--class", "synpl~", "--setup", "synpl_tilde_setup", "--src", path])
        check("perform lists: a list of %d sent from perform is `%s`" % (n, want), r.returncode == 0
              and "outlets            s %s\n" % want in r.stdout and "emits_from_perform yes\n" in r.stdout, r.stdout)
    path = os.path.join(work_dir(), "synpl0.c")
    with open(path, "w") as f:
        f.write("#define NLIST 0\n" + SYNPL)
    r = gen_text("synpl0", ["--class", "synpl~", "--setup", "synpl_tilde_setup", "--src", path])
    check("perform lists: a signal class's list outlet that never sends is refused", r.returncode == 1
          and "a list outlet on a class whose lets the `sends` measurement does not cover" in r.stdout, r.stdout)


def variant(name, defines=()):
    """A copy in the work dir of the synthetic source `name` of tests/fixtures/externals-desc, with a `#define` line
    first for each of `defines`; -> its path."""
    path = os.path.join(work_dir(), "%s%s.c" % (name, "".join("_" + d.split()[0] for d in defines)))
    with open(os.path.join(TD, name + ".c")) as f:
        text = f.read()
    with open(path, "w") as f:
        f.write("".join("#define %s\n" % d for d in defines) + text)
    return path


def manifest_desc(tag, lines, row):
    """Describe a manifest of the header lines `lines` and the class row `row` (its source an absolute path): -> (the
    generator's run, the descriptor's text or "")."""
    d = os.path.join(work_dir(), "manifest-" + tag)
    os.makedirs(d, exist_ok=True)
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % os.path.join(g.EXT, "src", "pd") + lines + row)
    out = os.path.join(d, "out")
    shutil.rmtree(out, ignore_errors=True)
    r = gen_text("manifest-" + tag, ["--manifest", p, "--out", out])
    name = row.split("|")[0].strip()
    path = os.path.join(out, name + ".desc")
    return r, open(path).read() if r.returncode == 0 and os.path.exists(path) else ""


def test_setup_posts():
    """A setup's posts are not the class's: the driver gives them as `setuppost` rows, and a measurement that refuses a
    run with a post (`msgheap`, `flags`) measures a class whose setup posts, as libpd's start-up hook drops the line."""
    path = variant("synsetpost")
    exe = g.build_class("synsp", "synsp_setup", path, [], work_dir(), extrt_obj())
    rows = run(exe, ["reset 48000 64 0", "setup", "new synsp", "msg 0 0 size 10"])
    check("setup posts: the driver's row of the setup's post is `setuppost`, and no `post` row follows",
          ["setuppost", "2", "synsp version 1.0"] in rows and not any(r[0] == "post" for r in rows), rows)
    row = "synsp | synsp_setup | %s | x/synsetpost.c | BSD-3 | control | 0 | -\n" % path
    r, desc = manifest_desc("sp", "msgheap synsp size 100;200;400\n", row)
    check("setup posts: a class whose setup posts is measured by `msgheap`",
          re.search(r"^msgheap +size arg0 \* 4 \+ \d+ peak$", desc, re.M) is not None, r.stdout + desc)


def test_clock_lists():
    """A signal class's list outlet that a clock sends from (fiddle~'s pitch lists) is measured by
    `measure_perform_lists` too: lists of 2 and of 3 atoms are `c:list2` and `c:list3`, with `emits_from_perform no`;
    lists of two lengths are refused naming them."""
    for n in (2, 3):
        r = gen_text("synclk%d" % n, ["--class", "synclk~", "--setup", "synclk_tilde_setup", "--src",
                                       variant("synclk", ["NLIST %d" % n])])
        check("clock lists: a list of %d atoms sent from a clock is `c:list%d`" % (n, n), r.returncode == 0
              and "outlets            c:list%d\n" % n in r.stdout and "emits_from_perform no\n" in r.stdout
              and "clocks             1\n" in r.stdout, r.stdout)
    r = gen_text("synclkv", ["--class", "synclk~", "--setup", "synclk_tilde_setup", "--src",
                             variant("synclk", ["SYNCLK_VARY"])])
    check("clock lists: lists of 2 and 3 atoms from a clock are refused", r.returncode == 1
          and "outlet 0 is a list outlet whose length is 2/3 atoms" in r.stdout, r.stdout)


def test_tables_method():
    """A manifest's `tables <class> method <selector>`: a class that looks a table up only in that method is described
    with `tables method <selector>`, given the probe tables and the atoms of the message that name them measured
    (`atoms`, format 14): syntab's `read(s)` its one atom, synpair's `list` (pique's shape) its second and third, its list
    length and its count of messages measured on the two probe pairs (`unbounded` when it follows the cells, 1 when it
    does not); a method that takes heap gets no `atoms`. One whose constructor looks a table up, and a selector that is
    none of its methods, are refused; the line's malformed forms are refused naming the line."""
    row = "syntab | syntab_setup | %s | x/syntab.c | BSD-3 | control | 0 | -\n"
    r, desc = manifest_desc("tm", "tables syntab method read\n", row % variant("syntab"))
    check("tables method: `tables method read atoms 0`, format 14", desc.startswith("format             14\n")
          and "\ntables             method read atoms 0\n" in desc and "\nvariadic           none\n" in desc
          and "\nsends              bang=0:1 read=0:1\n" in desc, r.stdout + desc)
    prow = "synpair | synpair_setup | %s | x/synpair.c | BSD-3 | control | 0 | -\n"
    r, desc = manifest_desc("tmp", "tables synpair method list\n", prow % variant("synpair"))
    check("tables method: synpair's names are atoms 1 and 2, its lists 3 atoms, as many as the tables' peaks",
          desc.startswith("format             14\n") and "\ntables             method list atoms 1 2\n" in desc
          and "\noutlets            c:list3\n" in desc and "\nsends              list=0:unbounded\n" in desc, r.stdout + desc)
    r, desc = manifest_desc("tmp1", "tables synpair method list\n", prow % variant("synpair", ["SYNPAIR_ONE"]))
    check("tables method: a method that sends one list whatever the cells is `list=0:1`",
          "\ntables             method list atoms 1 2\n" in desc and "\nsends              list=0:1\n" in desc,
          r.stdout + desc)
    r, desc = manifest_desc("tmph", "tables synpair method list\n", prow % variant("synpair", ["SYNPAIR_HEAP"]))
    check("tables method: a method that takes heap gets no `atoms` (a note), and its list outlet stays unmeasured",
          r.returncode == 1 and "synpair: tables: `list 64 pdlang-probe-re pdlang-probe-im` allocates (1 heap calls)" in r.stdout
          and "outlet 0 is a list outlet whose length is never sent" in r.stdout, r.stdout + desc)
    w = work_dir()
    exe = g.build_class("syntab", "syntab_setup", variant("syntab"), [], w, extrt_obj(), tables=True)
    rows = run(exe, ["reset 48000 64 0", "setup", "table tabx 7 8 9", "new syntab", "msg 0 0 read tabx",
                     "reset 48000 64 0", "setup", "new syntab", "msg 0 0 read tabx"])
    emits = [r for r in rows if r[0] == "emit"]
    check("driver: `table` registers a table a method finds, until the next `reset`",
          ["table", "ok"] in rows and len(emits) == 1 and emits[0][4:] == ["float", "7"], rows)
    r, desc = manifest_desc("tmc", "tables syntab method read\n", row % variant("syntab", ["SYNTAB_CTOR"]))
    check("tables method: a constructor that looks a table up is refused", r.returncode == 1 and
          "syntab: refused: tables: the class looks a table up outside its `read` method" in r.stdout, r.stdout)
    r, desc = manifest_desc("tmn", "tables syntab method write\n", row % variant("syntab"))
    check("tables method: a selector that is no method is refused", r.returncode == 1 and
          "syntab: refused: tables: `write` is not one of the methods of the class (bang read)" in r.stdout, r.stdout)
    r, desc = manifest_desc("tmcr", "tables syntab\n", row % variant("syntab"))
    check("tables method: the creation form still gives `tables creation`", "\ntables             creation\n" in desc
          and "format             5\n" in desc, r.stdout + desc)
    for bad in ("tables syntab method\n", "tables syntab method read x\n", "tables syntab\ntables syntab ch\n"):
        r, _ = manifest_desc("tmbad", bad, row % variant("syntab"))
        check("tables method: `%s` is refused naming its line" % bad.strip().replace("\n", " / "),
              r.returncode != 0 and "manifest.txt:" in r.stdout and "tables" in r.stdout, r.stdout)


def test_fft_tables():
    """The driver's `fft N` gives a class that calls Pd's FFT the tables of N points from the heap a compiled patch gives,
    as its `pdlang_ext_fft_points` call does: a transform past them posts the runtime's line once and runs nothing, one
    within them posts nothing. The generator gives such a class the tables of its largest transform and describes it
    with `fft_points` (format 10): the size its creation gives and the float method that sets it at run time."""
    path = variant("synfft")
    w = work_dir()
    shared = g.build_shared([src("src/pd/fft.c")], [], w)
    exe = g.build_class("synfft~", "synfft_tilde_setup", path, [], w, extrt_obj(), shared)
    tail = ["setup", "new synfft~", "dsp 0", "in 0 0 const 1", "tick 0 16"]
    for n, posts in ((128, [256]), (256, []), (1024, [])):
        rows = run(exe, ["reset 48000 64 0", "fft %d" % n] + tail)
        got = [int(m.group(1)) for r in rows if r[0] == "post" and len(r) > 2 for m in [g.FFT_POST.search(r[2])] if m]
        check("fft tables: `fft %d` is taken, and a 256-point transform posts %s" % (n, posts or "nothing"),
              ["fft", "ok"] in rows and got == posts, rows)
    rows = subprocess.run([exe], input="reset 48000 64 0\nfft 4194304\n", stdout=subprocess.PIPE, text=True).stdout
    check("fft tables: tables past the driver's heap are refused (`fft failed`)", "fft\tfailed\n" in rows, rows)
    check("fft tables: the generator measures the 256-point transform and the `size` message past it",
          g.fft_points(exe, "synfft~", "") == 256 and g.fft_methods(exe, "synfft~", ["size(f)"], "") == ["size"],
          (g.fft_points(exe, "synfft~", ""), g.fft_methods(exe, "synfft~", ["size(f)"], "")))
    r = gen_text("synfft", ["--class", "synfft~", "--setup", "synfft_tilde_setup", "--src", path,
                            "--shared", src("src/pd/fft.c")])
    check("fft tables: the descriptor's `fft_points const 256 ; size message`, format 10", r.returncode == 0
          and r.stdout.startswith("format             10\n")
          and "\nfft_points         const 256 ; size message\n" in r.stdout, r.stdout)


def test_fft_atom():
    """A class whose first creation atom sets its transform (`fiddle~ 2048`), probed at the empty vector and sized ones:
    `fft_points const <empty's> ; arg0 <rule> within LO HI`, the heap's `heap_args` measured with no slack value past HI
    (the compiler refuses those), and its `size` message `size message arg0` when it sizes the transform as the atom does
    and runs in the box's own heap at a smaller value, plain `size message` when it does not (SYNFFT_MSG2: twice the
    atom's points; SYNFFT_LEAK: the old buffer kept). Vectors that differ at two atoms are refused."""
    vecs = ["--args", "", "--args", "128", "--args", "1024", "--args", "4096"]
    for defines, msg in (((), "size message arg0"), (("SYNFFT_MSG2 1",), "size message"),
                         (("SYNFFT_LEAK 1",), "size message")):
        path = variant("synfftarg", defines)
        r = gen_text("synfftarg", ["--class", "synfftarg~", "--setup", "synfftarg_tilde_setup", "--src", path,
                                   "--shared", src("src/pd/fft.c")] + vecs)
        want = "\nfft_points         const 256 ; arg0 arg0 * 1 within 128 4096 ; %s\n" % msg
        check("fft atom: `%s` with %s" % (want.strip(), " ".join(defines) or "the atom's sizing"),
              r.returncode == 0 and want in r.stdout and re.search(r"\nheap_args          arg0 heap arg0 \* 4( \+ \d+)?\n",
                                                                   r.stdout) is not None, r.stdout)
    w = work_dir()
    shared = g.build_shared([src("src/pd/fft.c")], [], w)
    exe = g.build_class("synfftarg~", "synfftarg_tilde_setup", variant("synfftarg"), [], w, extrt_obj(), shared)
    try:
        got = g.fft_atom(exe, "synfftarg~", ["128 1", "256 2"], [128, 256])
    except g.Refused as e:
        got = "refused: " + str(e)
    check("fft_atom refuses vectors that differ at 2 atoms", got.startswith("refused: fft: ") and "differ at 2 atoms" in got,
          got)


def test_aliases():
    """class_addcreator: a creator of the class's constructor and creation types is the descriptor's `aliases` line
    (format 10), and a box of its name is made as one of the class; a creator of other types is refused."""
    path = variant("synalias")
    exe = g.build_class("synal", "synal_setup", path, [], work_dir(), extrt_obj())
    rows = run(exe, ["reset 48000 64 0", "setup", "new synal.b 7", "describe 0", "msg 0 0 bang"])
    d = g.describe_rows(rows)
    check("aliases: a box of the creator's name is the class's, its creation atom passed",
          d.get("class") == "synal" and d.get("aliases") == "synal.b" and ["emit", "0", "0", "2", "float", "7"] in rows,
          rows)
    r = gen_text("synal", ["--class", "synal", "--setup", "synal_setup", "--src", path])
    check("aliases: the descriptor's `aliases synal.b`, format 10", r.returncode == 0
          and r.stdout.startswith("format             10\n") and "\naliases            synal.b\n" in r.stdout, r.stdout)
    r = gen_text("synalo", ["--class", "synal", "--setup", "synal_setup", "--src", variant("synalias", ["SYNAL_OTHER"])])
    check("aliases: a creator of other creation types is refused", r.returncode == 1
          and "a creator of its constructor takes other creation arguments than the class (`creators other_types "
          "synal.b`)" in r.stdout, r.stdout)


# A synthetic class whose constructor mallocs 16 MiB, past the runtime's 8 MiB heap (ELSE's fdn.rev~ takes 32 MiB).
SYNBIG = r'''#include "m_pd.h"
#include <stdlib.h>
static t_class *synbig_class;
typedef struct _synbig { t_object x_obj; float *x_buf; } t_synbig;
static void *synbig_new(void)
{
    t_synbig *x = (t_synbig *)pd_new(synbig_class);
    x->x_buf = (float *)malloc(16 << 20);
    outlet_new(&x->x_obj, &s_float);
    return x;
}
void synbig_setup(void)
{
    synbig_class = class_new(gensym("synbig"), (t_newmethod)synbig_new, 0, sizeof(t_synbig), 0, 0);
}
'''


def test_constructor_posts():
    """A constructor the runtime abandons is refused with the runtime's post, which names the bytes requested."""
    path = os.path.join(work_dir(), "synbig.c")
    with open(path, "w") as f:
        f.write(SYNBIG)
    r = gen_text("synbig", ["--class", "synbig", "--setup", "synbig_setup", "--src", path])
    check("constructor failed: the refusal holds the runtime's post", r.returncode == 1
          and "refused: constructor failed (pdlang: synbig heap full (16777232 bytes requested)" in r.stdout, r.stdout)


def test_getbytes_header():
    """A manifest's `getbytes-header` class is built with the getbytes that writes malloc's header (HDR_GETBYTES_FLAGS):
    a synthetic class whose constructor reallocs its getbytes block (as ELSE's `limit` does in a method) is described,
    its heap_ctor the grown block and its header unit; without the line the realloc is refused and so is the class. The
    line names a class of the rows."""
    d = os.path.join(work_dir(), "manifest-hdr")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synhdr.c")
    with open(path, "w") as f:
        f.write('#include <stdlib.h>\n#include "m_pd.h"\nstatic t_class *synhdr_class;\n'
                'typedef struct _synhdr { t_object x_obj; char *x_p; } t_synhdr;\n'
                'static void *synhdr_new(void) { t_synhdr *x = (t_synhdr *)pd_new(synhdr_class);\n'
                '  x->x_p = getbytes(64); x->x_p = realloc(x->x_p, 128); outlet_new(&x->x_obj, &s_float); return x; }\n'
                'void synhdr_setup(void) { synhdr_class = class_new(gensym("synhdr"), (t_newmethod)synhdr_new, 0, '
                'sizeof(t_synhdr), 0, 0); }\n')
    pd = os.path.join(g.EXT, "src", "pd")
    row = "synhdr | synhdr_setup | %s | x/synhdr.c | BSD-3 | control | 0 | -\n" % path
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "getbytes-header synhdr\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: a `getbytes-header` line lists its class", head["getbytes-header"] == ["synhdr"], head)
    out = os.path.join(d, "out")
    r = gen_text("manifest-hdr", ["--manifest", p, "--out", out])
    desc = open(os.path.join(out, "synhdr.desc")).read() if r.returncode == 0 else ""
    check("a `getbytes-header` class reallocs its getbytes block: heap_ctor is the grown block and its header",
          re.search(r"^heap_ctor +const 144$", desc, re.M), r.stdout + desc)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + row)
    r = gen_text("manifest-hdr-plain", ["--manifest", p, "--out", os.path.join(d, "out-plain")])
    check("without the line the realloc of a getbytes block is refused, and so is the class",
          r.returncode == 1 and "externals: synhdr: refused:" in r.stdout, r.stdout)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "getbytes-header nosuch\n" + row)
    r = gen_text("manifest-hdr-bad", ["--manifest", p, "--out", os.path.join(d, "out-bad")])
    check("read_manifest: a `getbytes-header` line naming no class row is refused", r.returncode == 1
          and "`getbytes-header nosuch` names no class row" in r.stdout, r.stdout)


# A class whose methods allocate past its constructor: `size` and `keep` resize a buffer of 8 bytes a sample (`keep`
# only once `arm` came), `dur` one of a duration in ms at the sample rate, a list one of its atoms; `set` leaks 256 bytes
# a call; `square` grows as its argument squared, `odd` by more at each call, `none` not at all.
SYNMH = r'''#include <stdlib.h>
#include "m_pd.h"
static t_class *synmh_class;
typedef struct _synmh { t_object x_obj; double *x_buf; double *x_dur; t_atom *x_list; int x_armed, x_k; } t_synmh;
static void synmh_size(t_synmh *x, t_floatarg f) { x->x_buf = realloc(x->x_buf, sizeof(double) * (f < 1 ? 1 : (int)f)); }
static void synmh_arm(t_synmh *x) { x->x_armed = 1; }
static void synmh_keep(t_synmh *x, t_floatarg f) { if (x->x_armed) synmh_size(x, f); }
static void synmh_dur(t_synmh *x, t_floatarg f) {
    x->x_dur = realloc(x->x_dur, sizeof(double) * ((int)(f * sys_getsr() * 0.001) + 1)); }
static void synmh_list(t_synmh *x, t_symbol *s, int ac, t_atom *av) {
    (void)s; (void)av; x->x_list = realloc(x->x_list, sizeof(t_atom) * ac); }
static void synmh_set(t_synmh *x) { (void)x; (void)malloc(256); }
static void synmh_square(t_synmh *x, t_floatarg f) { x->x_buf = realloc(x->x_buf, 8 * (int)f * (int)f); }
static void synmh_odd(t_synmh *x) { (void)malloc(16 << x->x_k++); }
static void synmh_none(t_synmh *x) { (void)x; }
static void *synmh_new(void) {
    t_synmh *x = (t_synmh *)pd_new(synmh_class);
    x->x_buf = malloc(16); x->x_dur = malloc(16); x->x_list = malloc(16); x->x_armed = x->x_k = 0;
    outlet_new(&x->x_obj, &s_float);
    return x; }
void synmh_setup(void) {
    synmh_class = class_new(gensym("synmh"), (t_newmethod)synmh_new, 0, sizeof(t_synmh), 0, 0);
    class_addlist(synmh_class, synmh_list);
    class_addmethod(synmh_class, (t_method)synmh_size, gensym("size"), A_FLOAT, 0);
    class_addmethod(synmh_class, (t_method)synmh_arm, gensym("arm"), 0);
    class_addmethod(synmh_class, (t_method)synmh_keep, gensym("keep"), A_FLOAT, 0);
    class_addmethod(synmh_class, (t_method)synmh_dur, gensym("dur"), A_FLOAT, 0);
    class_addmethod(synmh_class, (t_method)synmh_set, gensym("set"), 0);
    class_addmethod(synmh_class, (t_method)synmh_square, gensym("square"), A_FLOAT, 0);
    class_addmethod(synmh_class, (t_method)synmh_odd, gensym("odd"), 0);
    class_addmethod(synmh_class, (t_method)synmh_none, gensym("none"), 0);
}
'''


def test_msgheap():
    """A manifest's `msgheap` lines: the synthetic class above is described with a `msgheap` line after its other lines
    (pdlang's ext.rs `MsgHeap` reads it), a resize fitted as a `peak` rule over the message's float atom or its atom
    count (a vector `<k>*<atom>`), a leak as an `each` rule, a duration at the sample rate marked `sr`, a method that
    allocates only after a lead-in measured on the `msgheap-state` instance; a method no rule fits, one that grows by
    another amount each call and one that takes nothing are refused, naming the method, and so is a selector that is no
    method; a `msgheap` line naming no class row, a method given twice and a `msgheap-state` line without a `msgheap`
    line are refused naming the line."""
    d = os.path.join(work_dir(), "manifest-mh")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synmh.c")
    with open(path, "w") as f:
        f.write(SYNMH)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "synmh | synmh_setup | %s | x/synmh.c | BSD-3 | control | 0 | -\n" % path
    p = os.path.join(d, "manifest.txt")
    lines = ("msgheap synmh set -;1 2\nmsgheap synmh size 100;200;400\nmsgheap synmh dur 10;20;30\n"
             "msgheap synmh list 10*1;20*1;30*1\nmsgheap synmh keep 100;200\nmsgheap-state synmh - , arm\n")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + lines + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: the `msgheap` lines of a class, a `-` vector the empty message, and its `msgheap-state`",
          head["msgheap"] == {"synmh": [("set", ["", "1 2"]), ("size", ["100", "200", "400"]), ("dur", ["10", "20", "30"]),
                                        ("list", ["10*1", "20*1", "30*1"]), ("keep", ["100", "200"])]}
          and head["msgheap-state"] == {"synmh": ("", ["arm"])}, head)
    check("expand_vector: `<k>*<atom>` is k copies", g.expand_vector("2*1 x 3*-0.5") == ["1", "1", "x", "-0.5", "-0.5", "-0.5"])
    out = os.path.join(d, "out")
    r = gen_text("manifest-mh", ["--manifest", p, "--out", out])
    desc = open(os.path.join(out, "synmh.desc")).read() if r.returncode == 0 else ""
    m = re.search(r"^msgheap +(.*)$", desc, re.M)
    got = m.group(1) if m else r.stdout + desc
    want = (r"list count \* 16 \+ \d+ peak ; size arg0 \* 8 \+ \d+ peak ; keep arg0 \* 8 \+ \d+ peak ; "
            r"dur arg0 \* 384 \+ \d+ peak sr ; set const 272 each")
    check("msgheap: peak rules over an atom and the atom count, `sr`, a lead-in, an `each` leak, in methods order",
          re.fullmatch(want, got) is not None and desc.endswith(m.group(0) + "\n"), got)
    exe = g.build_class("synmh", "synmh_setup", path, [], work_dir(), extrt_obj())
    methods = g.probe_vector(exe, "synmh", "")["methods"]
    for entries, state, why in (
            ([("square", ["10", "20", "30"])], None, "bytes at 48000 Hz, matched by no rule over the message's atoms 10;20;30"),
            ([("odd", ["-"])], None, "`odd` at 48000 Hz takes 32, 48, 80 bytes over 3 calls: neither a resize"),
            ([("none", ["-"])], None, "`none` at 48000 Hz takes no heap past the"),
            ([("keep", ["100"])], None, "`keep 100` at 48000 Hz takes no heap past the"),
            ([("nosuch", ["1"])], None, "`nosuch` is not one of the methods of the class"),
            ([("list", ["65*1"])], None, "a `list` of 65 atoms is past the 64 the driver passes")):
        try:
            got = g.measure_msgheap(exe, "synmh", methods, [(s, ["" if v == "-" else v for v in vs]) for s, vs in entries],
                                    state or ("", []))
        except g.Refused as e:
            got = "refused: " + str(e)
        check("msgheap refuses: %s" % why, got.startswith("refused: msgheap: ") and why in got, got)
    for bad, why in (("msgheap nosuch size 1\n", "`msgheap nosuch` names no class row"),
                     ("msgheap synmh size 1\nmsgheap synmh size 2\n", "`msgheap synmh size` given twice"),
                     ("msgheap synmh size\n", "want `msgheap <class> <selector> <vector>;<vector>...`"),
                     ("msgheap synmh size 1;;2\n", "an empty vector"),
                     ("msgheap-state synmh - , arm\n", "`msgheap-state synmh` names a class no `msgheap` line measures")):
        with open(p, "w") as f:
            f.write(MANIFEST_HEAD % pd + bad + row)
        r = gen_text("manifest-mh-bad", ["--manifest", p, "--out", os.path.join(d, "out-bad")])
        check("read_manifest refuses: %s" % why, r.returncode == 1 and why in r.stdout, r.stdout)


# A class whose `go` keeps a block of 32 bytes (48 with malloc's header) it never frees on each call once the trigger is on and `seg` came (as ELSE's envgen~
# copies its release segments on each attack once it has a sustain point and segments): the trigger is the creation flag
# `-hold <f>` or the method `hold <f>`, on for a value other than 0; `-any` turns it on whatever its value; `own` leaks
# with no trigger, `grow` resizes one block (a resize, not a leak), `none` takes nothing.
SYNLK = r'''#include <stdlib.h>
#include "m_pd.h"
static t_class *synlk_class;
typedef struct _synlk { t_object x_obj; int x_hold, x_seg; void *x_buf; int x_k; } t_synlk;
static void synlk_hold(t_synlk *x, t_floatarg f) { x->x_hold = f != 0; }
static void synlk_seg(t_synlk *x) { x->x_seg = 1; }
static void synlk_go(t_synlk *x) { if (x->x_hold && x->x_seg) (void)malloc(32); }
static void synlk_own(t_synlk *x) { (void)x; (void)malloc(32); }
static void synlk_grow(t_synlk *x) { if (x->x_hold) x->x_buf = realloc(x->x_buf, 64); }
static void synlk_none(t_synlk *x) { (void)x; }
static void *synlk_new(t_symbol *s, int ac, t_atom *av) {
    t_synlk *x = (t_synlk *)pd_new(synlk_class);
    int i;
    (void)s;
    x->x_hold = x->x_seg = 0; x->x_buf = malloc(16);
    for (i = 0; i + 1 < ac; i++)
        if (av[i].a_type == A_SYMBOL && av[i].a_w.w_symbol == gensym("-hold")) x->x_hold = atom_getfloat(av + i + 1) != 0;
        else if (av[i].a_type == A_SYMBOL && av[i].a_w.w_symbol == gensym("-any")) x->x_hold = 1;
    outlet_new(&x->x_obj, &s_float);
    return x; }
void synlk_setup(void) {
    synlk_class = class_new(gensym("synlk"), (t_newmethod)synlk_new, 0, sizeof(t_synlk), 0, A_GIMME, 0);
    class_addmethod(synlk_class, (t_method)synlk_hold, gensym("hold"), A_FLOAT, 0);
    class_addmethod(synlk_class, (t_method)synlk_seg, gensym("seg"), 0);
    class_addmethod(synlk_class, (t_method)synlk_go, gensym("go"), 0);
    class_addmethod(synlk_class, (t_method)synlk_own, gensym("own"), 0);
    class_addmethod(synlk_class, (t_method)synlk_grow, gensym("grow"), 0);
    class_addmethod(synlk_class, (t_method)synlk_none, gensym("none"), 0);
}
'''


def test_leaks():
    """A manifest's `leak` lines: the synthetic class above is described with a `leaks` line last (pdlang's ext.rs `Leak`
    reads it) and the `format 7` line first, one entry per trigger, a flag and a method, after the lead-in its call
    needs; a trigger that turns on no leak without the lead-in, a call that leaks without the trigger, a flag that leaks
    at 0, a resize, a call or a trigger that is no method are refused naming the class's measurement; a `leak` line
    without a value, one naming no class row and a trigger given twice are refused naming the line."""
    d = os.path.join(work_dir(), "manifest-lk")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synlk.c")
    with open(path, "w") as f:
        f.write(SYNLK)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "synlk | synlk_setup | %s | x/synlk.c | BSD-3 | control | 0 | -\n" % path
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + "leak synlk -hold 2 , seg , go\nleak synlk hold 1 , seg , go\n" + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: the `leak` lines of a class, each (trigger, value, lead-in, call)",
          head["leak"] == {"synlk": [("-hold", "2", ["seg"], "go"), ("hold", "1", ["seg"], "go")]}, head)
    out = os.path.join(d, "out")
    r = gen_text("manifest-lk", ["--manifest", p, "--out", out])
    desc = open(os.path.join(out, "synlk.desc")).read() if r.returncode == 0 else r.stdout
    check("leaks: a flag and a method entry, the line last and `format 7` first",
          desc.endswith("%-19s-hold go ; hold go\n" % "leaks") and desc.startswith("%-19s7\n" % "format"), desc)
    exe = g.build_class("synlk", "synlk_setup", path, [], work_dir(), extrt_obj())
    methods = g.probe_vector(exe, "synlk", "")["methods"]
    for entry, why in ((("-hold", "2", [], "go"), "`go` after `-hold 2` takes 0, 0, 0 bytes over 3 calls, not the same"),
                       (("hold", "2", ["seg"], "own"), "`own` without `hold` takes 48, 48, 48 bytes over 3 calls: the leak is"),
                       (("-any", "2", ["seg"], "go"), "`go` after `-any 0` takes 48, 48, 48 bytes over 3 calls"),
                       (("hold", "2", ["seg"], "grow"), "`grow` after `hold 2` takes"),
                       (("hold", "2", ["seg"], "nosuch"), "`nosuch` is not one of the methods of the class"),
                       (("nosuch", "2", ["seg"], "go"), "`nosuch` is neither a flag `-<word>` nor one of the methods")):
        try:
            got = g.measure_leaks(exe, "synlk", methods, [entry], "")
        except g.Refused as e:
            got = "refused: " + str(e)
        check("leaks refuses: %s" % why, got.startswith("refused: leaks: ") and why in got, got)
    check("is_flag: `-<word>`, not a negative number", g.is_flag("-hold") and not g.is_flag("-2") and not g.is_flag("hold"))
    for bad, why in (("leak synlk hold , seg , go\n", "want `leak <class> <trigger> <value> [, <message>]... , <call>`"),
                     ("leak synlk hold 1\n", "want `leak <class> <trigger> <value>"),
                     ("leak nosuch hold 1 , go\n", "`leak nosuch` names no class row"),
                     ("leak synlk hold 1 , go\nleak synlk hold 2 , go\n", "`leak synlk hold` given twice")):
        with open(p, "w") as f:
            f.write(MANIFEST_HEAD % pd + bad + row)
        r = gen_text("manifest-lk-bad", ["--manifest", p, "--out", os.path.join(d, "out-bad")])
        check("read_manifest refuses: %s" % why, r.returncode == 1 and why in r.stdout, r.stdout)


# A class whose creation flags size its heap: `-size` a block of 8 bytes an element, `-eq` one of 4 bytes per element
# and unit of `eq` (so the two together grow as their product), `-dur` one of a duration in ms at the sample rate, `-sq`
# one that grows as its value squared; `-n` makes a bang send a list of that many floats from its float outlet, and
# `-seed` does nothing.
SYNFL = r'''#include <stdlib.h>
#include <string.h>
#include "m_pd.h"
static t_class *synfl_class;
typedef struct _synfl { t_object x_obj; void *x_a, *x_b, *x_c, *x_d; int x_n; } t_synfl;
static void synfl_bang(t_synfl *x) {
    t_atom at[8]; int i;
    for (i = 0; i < x->x_n; i++) SETFLOAT(at + i, i);
    if (x->x_n == 1) outlet_float(x->x_obj.ob_outlet, 0); else outlet_list(x->x_obj.ob_outlet, &s_list, x->x_n, at); }
static void *synfl_new(t_symbol *s, int ac, t_atom *av) {
    t_synfl *x = (t_synfl *)pd_new(synfl_class);
    int size = 16, eq = 0, i; double dur = 0, sq = 0;
    (void)s;
    x->x_n = 1;
    for (i = 0; i + 1 < ac; i += 2) {
        const char *f = atom_getsymbol(av + i)->s_name; t_float v = atom_getfloat(av + i + 1);
        if (!strcmp(f, "-size")) size = (int)v;
        else if (!strcmp(f, "-eq")) eq = (int)v;
        else if (!strcmp(f, "-n")) x->x_n = v < 1 ? 1 : v > 8 ? 8 : (int)v;
        else if (!strcmp(f, "-dur")) dur = v;
        else if (!strcmp(f, "-sq")) sq = v;
    }
    x->x_a = malloc(8 * size); x->x_b = malloc(4 * size * eq + 16);
    x->x_c = malloc(8 * ((int)(dur * sys_getsr() * 0.001) + 1)); x->x_d = malloc(8 * (int)(sq * sq) + 16);
    outlet_new(&x->x_obj, &s_float);
    return x; }
void synfl_setup(void) {
    synfl_class = class_new(gensym("synfl"), (t_newmethod)synfl_new, 0, sizeof(t_synfl), 0, A_GIMME, 0);
    class_addbang(synfl_class, synfl_bang);
}
'''


def test_flags():
    """A manifest's `ctorflag` lines: the synthetic class above is described with a format-2 `flags` line (pdlang's
    ext.rs `CtorFlag` / `FlagPair` read it): `-size` and `-eq` as `heap` rules over the flag's float and their `pair`
    rule over both, `-dur` with `sr`, `-n` `refused` (a bang then sends a list from the float outlet), `-seed` no entry
    (it sizes nothing), and no pair for flags whose grid moves with the rate; a flag no rule fits is refused naming it;
    a `ctorflag` line naming no class row, a flag given twice, a word that is no flag and a value that is no float are
    refused naming the line; a manifest with no `ctorflag` line writes no `flags` line and no `format` line."""
    d = os.path.join(work_dir(), "manifest-fl")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synfl.c")
    with open(path, "w") as f:
        f.write(SYNFL)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "synfl | synfl_setup | %s | x/synfl.c | BSD-3 | control | 0 | -\n" % path
    p = os.path.join(d, "manifest.txt")
    lines = ("ctorflag synfl -size 100;1000;3000\nctorflag synfl -seed 1;2\nctorflag synfl -eq 1;2;5\n"
             "ctorflag synfl -n 1;3\nctorflag synfl -dur 10;20;30\n")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + lines + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: the `ctorflag` lines of a class, in the file's order",
          head["ctorflag"] == {"synfl": [("-size", ["100", "1000", "3000"]), ("-seed", ["1", "2"]), ("-eq", ["1", "2", "5"]),
                                         ("-n", ["1", "3"]), ("-dur", ["10", "20", "30"])]}, head)
    out = os.path.join(d, "out")
    r = gen_text("manifest-fl", ["--manifest", p, "--out", out])
    desc = open(os.path.join(out, "synfl.desc")).read() if r.returncode == 0 else ""
    m = re.search(r"^flags +(.*)$", desc, re.M)
    got = m.group(1) if m else r.stdout + desc
    want = (r"-size heap arg0 \* 8 \+ \d+ ; -eq heap arg0 \* 64 \+ \d+ ; -n refused ; -dur heap arg0 \* 384 \+ \d+ sr ; "
            r"-size -eq pair 4 8 0 \d+")
    check("flags: heap rules over the flag's float, `sr`, `refused`, no entry for `-seed`, the pair of two heap flags",
          re.fullmatch(want, got) is not None and desc.startswith("format             2\n")
          and desc.endswith(m.group(0) + "\n"), got)
    exe = g.build_class("synfl", "synfl_setup", path, [], work_dir(), extrt_obj())
    d0 = g.probe_vector(exe, "synfl", "")
    shape = (tuple(d0["inlets"]), tuple(d0["outlets"]))
    try:
        got = g.measure_flags(exe, "synfl", shape, d0["outlets"], None, "", [("-sq", ["10", "20", "30"])])
    except g.Refused as e:
        got = "refused: " + str(e)
    check("flags refuses a flag no rule fits, naming it",
          got.startswith("refused: flags: `-sq` takes ") and "matched by no rule over the value" in got, got)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + row)
    r = gen_text("manifest-fl-none", ["--manifest", p, "--out", os.path.join(d, "out-none")])
    plain = open(os.path.join(d, "out-none", "synfl.desc")).read() if r.returncode == 0 else ""
    check("without a `ctorflag` line: no `flags` line and no `format` line",
          plain and "\nflags " not in plain and not plain.startswith("format"), r.stdout + plain)
    for bad, why in (("ctorflag nosuch -size 1\n", "`ctorflag nosuch` names no class row"),
                     ("ctorflag synfl -size 1\nctorflag synfl -size 2\n", "`ctorflag synfl -size` given twice"),
                     ("ctorflag synfl size 1;2\n", "want `ctorflag <class> <flag> <value>;<value>...`, the flag `-<word>`"),
                     ("ctorflag synfl -size\n", "want `ctorflag <class> <flag> <value>;<value>...`, the flag `-<word>`"),
                     ("ctorflag synfl -size 1;x\n", "a `ctorflag` value is one float")):
        with open(p, "w") as f:
            f.write(MANIFEST_HEAD % pd + bad + row)
        r = gen_text("manifest-fl-bad", ["--manifest", p, "--out", os.path.join(d, "out-bad")])
        check("read_manifest refuses: %s" % why, r.returncode == 1 and why in r.stdout, r.stdout)


# A signal class whose flags size its heap as ELSE's fdn.rev~ does: `-size n` mallocs 2^n floats (n 22 by default, 16 MiB
# past the runtime's heap, clipped to 10..24), `-max m` 12 x m bytes (64 by default, raised to 4); `-hang` never moves
# past itself, so the constructor's loop never ends.
SYNP2 = r'''#include <stdlib.h>
#include <string.h>
#include "m_pd.h"
static t_class *synp2_class;
typedef struct _synp2 { t_object x_obj; float *x_buf; char *x_tap; } t_synp2;
static t_int *synp2_perform(t_int *w) { t_sample *in = (t_sample *)w[1], *out = (t_sample *)w[2]; int n = (int)w[3];
    while (n--) *out++ = *in++; return w + 4; }
static void synp2_dsp(t_synp2 *x, t_signal **sp) { (void)x; dsp_add(synp2_perform, 3, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n); }
static void *synp2_new(t_symbol *s, int ac, t_atom *av) {
    t_synp2 *x = (t_synp2 *)pd_new(synp2_class);
    int size = 22, max = 64;
    (void)s;
    while (ac > 0) {
        t_symbol *f = atom_getsymbol(av);
        if (!strcmp(f->s_name, "-size") && ac >= 2) { size = (int)atom_getfloat(av + 1); ac -= 2; av += 2; }
        else if (!strcmp(f->s_name, "-max") && ac >= 2) { max = (int)atom_getfloat(av + 1); ac -= 2; av += 2; }
        else if (!strcmp(f->s_name, "-hang")) continue;
        else { ac--; av++; }
    }
    if (size < 10) size = 10;
    if (size > 24) size = 24;
    if (max < 4) max = 4;
    x->x_buf = malloc(sizeof(float) * (1 << size));
    x->x_tap = malloc(12 * max);
    outlet_new(&x->x_obj, &s_signal);
    return x; }
void synp2_tilde_setup(void) {
    synp2_class = class_new(gensym("synp2~"), (t_newmethod)synp2_new, 0, sizeof(t_synp2), 0, A_GIMME, 0);
    class_addmethod(synp2_class, nullfn, gensym("signal"), 0);
    class_addmethod(synp2_class, (t_method)synp2_dsp, gensym("dsp"), A_CANT, 0);
}
'''


def test_heap_pow2():
    """A manifest's `heappow2` and `ctorhang` lines: the synthetic class above, described from `-size 10` (its bare box
    takes 16 MiB, past the runtime's heap), gets a format-9 `heap_pow2` line whose factors and constant the grid of both
    flags fits (pdlang's ext.rs `HeapPow2` reads it), its `heap_ctor` the line's sum at the defaults, its `upto` the
    runtime's heap, and the `flags` entry `-hang hangs`; a lower bound the class does not clip at, a `ctorhang` flag
    the constructor returns with and a malformed `heappow2` line are refused naming them."""
    d = os.path.join(work_dir(), "manifest-p2")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synp2.c")
    with open(path, "w") as f:
        f.write(SYNP2)
    pd = os.path.join(g.EXT, "src", "pd")
    row = "synp2~ | synp2_tilde_setup | %s | x/synp2.c | BSD-3 | signal | 0 | -size 10\n" % path
    p = os.path.join(d, "manifest.txt")
    good = ("heappow2 synp2~ -size pow2 default 22 clip 10 24 values 10;11;12\n"
            "heappow2 synp2~ -max line default 64 min 4 values 4;16;64\nctorhang synp2~ -hang\n")

    def gen(lines, tag):
        with open(p, "w") as f:
            f.write(MANIFEST_HEAD % pd + lines + row)
        r = gen_text("manifest-p2-" + tag, ["--manifest", p, "--out", os.path.join(d, "out-" + tag)])
        desc = os.path.join(d, "out-" + tag, "synp2~.desc")
        return r, open(desc).read() if r.returncode == 0 else ""

    head = None
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + good + row)
    head, _ = g.read_manifest(p)
    check("read_manifest: the `heappow2` and `ctorhang` lines of a class",
          head["heappow2"] == {"synp2~": [("-size", True, 22, 10, 24, [10, 11, 12]), ("-max", False, 64, 4, None, [4, 16, 64])]}
          and head["ctorhang"] == {"synp2~": ["-hang"]}, head)
    r, desc = gen(good, "good")
    m = re.search(r"^heap_pow2 +(.*)$", desc, re.M)
    got = m.group(1) if m else r.stdout + desc
    fit = re.fullmatch(r"-size pow2 4 default 22 clip 10 24 ; -max line 12 default 64 min 4 ; const (\d+) ; upto (\d+)", got)
    check("heap_pow2: 4 x 2^n and 12 x m fitted over the grid, the runtime's heap as `upto`",
          fit is not None and int(fit.group(2)) == g.extrt_heap_bytes() == 1 << 23, got)
    if fit:
        bare = 4 * (1 << 22) + 12 * 64 + int(fit.group(1))
        check("heap_pow2: `heap_ctor` the sum at the defaults, `-hang hangs`, format 9, the line last",
              desc.startswith("format             9\n") and "\nheap_ctor          const %d\n" % bare in desc
              and "\nflags              -hang hangs\n" in desc and desc.endswith(m.group(0) + "\n"), desc)
    r, _ = gen(good.replace("clip 10 24 values 10;11;12", "clip 12 24 values 12;13;14"), "clip")
    check("heap_pow2 refuses a lower bound the class does not clip at, naming it",
          r.returncode == 1 and "-size is not clipped to 12" in r.stdout, r.stdout)
    r, _ = gen(good.replace("ctorhang synp2~ -hang", "ctorhang synp2~ -other"), "returns")
    check("ctorhang refuses a flag the constructor returns with",
          r.returncode == 1 and "ctorhang: the constructor returned for `synp2~ -size 10 -other`" in r.stdout, r.stdout)
    for bad in ("heappow2 synp2~ -size pow2 default 22 min 10 values 10;11\n",
                "heappow2 synp2~ -size pow2 default 30 clip 10 24 values 10;11\n",
                "heappow2 synp2~ -size cube default 22 clip 10 24 values 10;11\n",
                "heappow2 synp2~ -size pow2 default 22 clip 10 24 values 10\n"):
        r, _ = gen(bad, "bad")
        check("read_manifest refuses `%s`" % bad.strip(), r.returncode == 1 and "heappow2" in r.stdout, r.stdout)


# A signal class whose float creation atoms size its heap: `size` (atom 0, the last float of a vector in Pd's way, 100
# by default) doubles, `dur` (atom 1) milliseconds of doubles at the sample rate, `cap` (atom 2) blocks of 16 bytes
# capped at 64; the template's ALLOC picks which of them a class allocates.
SYNHA = r'''#include <stdlib.h>
#include <math.h>
#include "m_pd.h"
static t_class *NAME_class;
typedef struct _NAME { t_object x_obj; void *x_a; } t_NAME;
static t_int *NAME_perform(t_int *w) { t_sample *in = (t_sample *)w[1], *out = (t_sample *)w[2]; int n = (int)w[3];
    while (n--) *out++ = *in++; return w + 4; }
static void NAME_dsp(t_NAME *x, t_signal **sp) { (void)x; dsp_add(NAME_perform, 3, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n); }
static void *NAME_new(t_symbol *s, int ac, t_atom *av) {
    t_NAME *x = (t_NAME *)pd_new(NAME_class);
    double size = 100, dur = 0, cap = 8; int i;
    (void)s;
    for (i = 0; i < ac; i++) { t_float v = atom_getfloat(av + i); if (i == 0) size = v; if (i == 1) dur = v; if (i == 2) cap = v; }
    if (size < 1) size = 1;
    if (cap > 64) cap = 64;
    x->x_a = ALLOC;
    outlet_new(&x->x_obj, &s_signal);
    return x; }
void NAME_setup(void) {
    NAME_class = class_new(gensym("NAME~"), (t_newmethod)NAME_new, 0, sizeof(t_NAME), 0, A_GIMME, 0);
    class_addmethod(NAME_class, nullfn, gensym("signal"), 0);
    class_addmethod(NAME_class, (t_method)NAME_dsp, gensym("dsp"), A_CANT, 0);
}
'''
SYNHA_ALLOC = {"synhs": "malloc(8 * (int)size)", "synhd": "malloc(8 * ((int)ceil(dur * sys_getsr() * 0.001) + 1))",
               "synhc": "malloc(16 * (int)cap + 16)", "synhq": "malloc(4 * (int)size)"}


def test_heap_args():
    """Creation vectors that size the heap: a class whose manifest row has the empty vector and vectors differing at one
    float atom is described with a format-3 `heap_args` line (pdlang's ext.rs `ArgHeap` reads it) and its `heap_ctor`
    the empty vector's: a size over atom 0, its offset raised to cover the rounding of the runtime's 16-byte units; a duration
    over atom 1 marked `sr`; a capped size as `upto` the largest value measured with the largest heap; vectors that differ
    at two atoms or hold a symbol are refused; a row of no sizing atom keeps its one `heap_ctor` rule and no line."""
    d = os.path.join(work_dir(), "manifest-ha")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    vectors = {"synhs": "-;1000;2000;4000", "synhd": "-;0 1000;0 2000;0 4000", "synhc": "-;0 0 10;0 0 100;0 0 1000",
               "synhq": "-;1000;2000;4000"}
    rows = ""
    for name, alloc in SYNHA_ALLOC.items():
        path = os.path.join(d, name + ".c")
        with open(path, "w") as f:
            f.write(SYNHA.replace("NAME", name).replace("ALLOC", alloc))
        rows += "%s~ | %s_setup | %s | x/%s.c | BSD-3 | signal | 0 | %s\n" % (name, name, path, name, vectors[name])
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + rows)
    out = os.path.join(d, "out")
    r = gen_text("manifest-ha", ["--manifest", p, "--out", out])
    descs = {n: open(os.path.join(out, n + "~.desc")).read() if os.path.exists(os.path.join(out, n + "~.desc")) else ""
             for n in SYNHA_ALLOC}

    def line(n, key):
        m = re.search(r"^%s +(.*)$" % key, descs[n], re.M)
        return m.group(1) if m else ""

    check("heap_args: the manifest's rows described", r.returncode == 0 and all(descs.values()), r.stdout)
    check("heap_args: a format-3 descriptor, its line last, its heap_ctor the empty vector's",
          all(descs[n].startswith("format             3\n") and descs[n].endswith("heap_args          %s\n" % line(n, "heap_args"))
              for n in SYNHA_ALLOC) and line("synhs", "heap_ctor") == "const 816", {n: descs[n][-200:] for n in descs})
    # 8 * x bytes and malloc's header, in 16-byte units: at least the fit at the manifest's values
    check("heap_args: a size over atom 0", re.fullmatch(r"arg0 heap arg0 \* 8 \+ \d+", line("synhs", "heap_args")) is not None,
          line("synhs", "heap_args"))
    # 4 * x bytes in 16-byte units: the rule holds at each value after the largest measured one, not only at those
    m = re.fullmatch(r"arg0 heap arg0 \* 4 \+ (\d+)", line("synhq", "heap_args"))
    exe = g.build_class("synhq~", "synhq_setup", os.path.join(d, "synhq.c"), [], work_dir(), extrt_obj())
    over = [x for x in range(4001, 4017) if m and g.flag_heap(exe, "synhq~", str(x), 48000) > 4 * x + int(m.group(1))]
    check("heap_args: the offset covers the 16-byte rounding of the values after the largest measured one",
          m is not None and not over, (line("synhq", "heap_args"), over))
    check("heap_args: a duration over atom 1 is `sr`",
          re.fullmatch(r"arg1 heap arg1 \* 384 \+ \d+ sr", line("synhd", "heap_args")) is not None, line("synhd", "heap_args"))
    check("heap_args: a capped size is measured `upto` its largest value, with its largest heap",
          re.fullmatch(r"arg2 upto 1000 heap const \d+", line("synhc", "heap_args")) is not None, line("synhc", "heap_args"))
    entry = [0, None, 8, 16, False]
    check("heap_args_eval: the atom rounded up, an `sr` entry scaled from 48 kHz",
          g.heap_args_eval(entry, 999.5, 96000) == 8016 and g.heap_args_eval([1, None, 384, 16, True], 1000, 96000) == 768016,
          entry)
    exe = g.build_class("synhs~", "synhs_setup", os.path.join(d, "synhs.c"), [], work_dir(), extrt_obj())
    for vecs, why in ((["1 2", "3 4"], "differ at 2 atoms, not one"),
                      (["1", "x"], "are not floats of one length")):
        try:
            got = g.measure_heap_args(exe, "synhs~", vecs, 800)
        except g.Refused as e:
            got = "refused: " + str(e)
        check("measure_heap_args refuses vectors that %s" % why, got.startswith("refused: heap_args: ") and why in got, got)


# SYNHA's allocations past `size`: a default buffer of half a second of doubles at the sample rate, and one that grows
# with the square of the rate
SYNHR_ALLOC = {"synhr": "malloc(8 * (int)(sys_getsr() / 2))",
               "synhn": "malloc(8 * (int)(sys_getsr() / 96000 * sys_getsr() / 2))"}


def test_heap_sr():
    """A class whose heap with no creation atom grows with the sample rate (a default buffer of `ms * sr / 1000`
    samples) is described with a format-4 `heap_sr` line, last, the least step per 48 kHz above 48 kHz that covers its
    heap at 96 and 192 kHz (pdlang's ext.rs `ExtClass::ctor_heap` reads it), and its other lines as without it; one whose
    heap does not grow by one step per 48 kHz is refused naming the class; a class whose heap does not move with the rate
    has no `heap_sr` line and keeps its format."""
    d = os.path.join(work_dir(), "manifest-hr")
    os.makedirs(d, exist_ok=True)
    pd = os.path.join(g.EXT, "src", "pd")
    rows = ""
    for name, alloc in SYNHR_ALLOC.items():
        path = os.path.join(d, name + ".c")
        with open(path, "w") as f:
            f.write(SYNHA.replace("NAME", name).replace("ALLOC", alloc))
        rows += "%s~ | %s_setup | %s | x/%s.c | BSD-3 | signal | 0 | -\n" % (name, name, path, name)
    p = os.path.join(d, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + rows.splitlines(True)[0])
    out = os.path.join(d, "out")
    r = gen_text("manifest-hr", ["--manifest", p, "--out", out])
    desc = open(os.path.join(out, "synhr~.desc")).read() if r.returncode == 0 else ""
    m = re.search(r"^heap_sr +(\d+)\n\Z", desc, re.M)
    exe = g.build_class("synhr~", "synhr_setup", os.path.join(d, "synhr.c"), [], work_dir(), extrt_obj())
    heaps = {sr: g.flag_heap(exe, "synhr~", "", sr) for sr in (48000, 96000, 192000)}
    ctor = re.search(r"^heap_ctor +const (\d+)$", desc, re.M)
    check("heap_sr: a format-4 descriptor, its line last, its heap_ctor the 48 kHz heap",
          m is not None and desc.startswith("format             4\n") and ctor is not None
          and int(ctor.group(1)) == heaps[48000], (r.stdout, desc[-300:]))
    D = int(m.group(1)) if m else 0
    check("heap_sr: the least step covering 96 and 192 kHz, half a second of doubles",
          ctor is not None and 192000 <= D <= 192016
          and all(g.heap_sr_eval(int(ctor.group(1)), D, sr) >= h for sr, h in heaps.items())
          and g.heap_sr_eval(int(ctor.group(1)), D - 1, 96000) < heaps[96000], (D, heaps))
    check("heap_sr_eval: rounded up above 48 kHz, the 48 kHz heap below it",
          g.heap_sr_eval(768080, 768000, 96000) == 1536080 and g.heap_sr_eval(768080, 768000, 44100) == 768080
          and g.heap_sr_eval(0, 768000, 48001) == 16, D)
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % pd + rows)
    r = gen_text("manifest-hr-n", ["--manifest", p, "--out", os.path.join(d, "out-n")])
    check("heap_sr: a heap that grows faster than one step per 48 kHz is refused naming the class",
          r.returncode == 1 and "synhn~" in r.stdout and "heap_sr: `synhn~` takes " in r.stdout
          and "not one step per 48 kHz" in r.stdout, r.stdout)
    path = os.path.join(d, "synhs.c")
    with open(path, "w") as f:
        f.write(SYNHA.replace("NAME", "synhs").replace("ALLOC", SYNHA_ALLOC["synhs"]))
    exe = g.build_class("synhs~", "synhs_setup", path, [], work_dir(), extrt_obj())
    check("measure_heap_sr: 0 for a heap that does not move with the rate", g.measure_heap_sr(exe, "synhs~", 816) == 0,
          g.flag_heap(exe, "synhs~", "", 96000))


# A signal class whose creation shape sizes its heap as fiddle~'s peaks and sigmund~'s words do: a leading float is a
# count of 8-byte records, truncated and clipped to 0..20, and each word `a` or `b` makes an outlet and grows an array of
# 16 bytes an outlet.
SYNSH = r'''#include <string.h>
#include "m_pd.h"
static t_class *synsh_class;
typedef struct _synsh { t_object x_obj; char *x_rec; char *x_outs; int x_nout; } t_synsh;
static t_int *synsh_perform(t_int *w) { t_sample *in = (t_sample *)w[1], *out = (t_sample *)w[2]; int n = (int)w[3];
    while (n--) *out++ = *in++; return w + 4; }
static void synsh_dsp(t_synsh *x, t_signal **sp) { (void)x; dsp_add(synsh_perform, 3, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n); }
static void *synsh_new(t_symbol *s, int ac, t_atom *av) {
    t_synsh *x = (t_synsh *)pd_new(synsh_class);
    int i, n = ac > 0 && av[0].a_type == A_FLOAT ? (int)av[0].a_w.w_float : 0;
    (void)s;
    if (n < 0) n = 0;
    if (n > 20) n = 20;
    x->x_rec = getbytes(8 * n);
    x->x_outs = getbytes(0);
    x->x_nout = 0;
    for (i = 0; i < ac; i++)
        if (av[i].a_type == A_SYMBOL && (!strcmp(av[i].a_w.w_symbol->s_name, "a") || !strcmp(av[i].a_w.w_symbol->s_name, "b"))) {
            x->x_outs = resizebytes(x->x_outs, 16 * x->x_nout, 16 * (x->x_nout + 1));
            x->x_nout++;
            outlet_new(&x->x_obj, &s_float);
        }
    outlet_new(&x->x_obj, &s_signal);
    return x; }
void synsh_tilde_setup(void) {
    synsh_class = class_new(gensym("synsh~"), (t_newmethod)synsh_new, 0, sizeof(t_synsh), 0, A_GIMME, 0);
    class_addmethod(synsh_class, nullfn, gensym("signal"), 0);
    class_addmethod(synsh_class, (t_method)synsh_dsp, gensym("dsp"), A_CANT, 0);
}
'''


def test_heap_shape():
    """The heap a creation shape adds past the default shape's (`measure_heap_shape`, the format-11 `heap_shape` line
    pdlang's ext.rs `ShapeTerm` reads): a float atom the C truncates and clips is measured at each integer of its clip,
    and an outlet word at 1 to HEAP_SHAPE_WORDS copies; each rule (`fit_shape`) is a bound at every count measured, the
    clamp at 0 taking the counts that add nothing; a clip the C does not hold is refused naming the atom, and a shape that
    adds nothing writes no term."""
    check("fit_shape: fiddle~'s peaks, 16-byte units of 8 bytes a peak past the one of getbytes(0)",
          g.fit_shape([(n, -(-8 * n // 16) * 16 - 16 if n else 0) for n in range(101)]) == (8, -8),
          g.fit_shape([(n, -(-8 * n // 16) * 16 - 16 if n else 0) for n in range(101)]))
    check("fit_shape: sigmund~'s words, one unit a word past two", g.fit_shape([(1, -16), (2, 0), (3, 16), (8, 96)])
          == (16, -32), g.fit_shape([(1, -16), (2, 0), (3, 16), (8, 96)]))
    check("fit_shape: None when no count adds heap; a constant for one count",
          g.fit_shape([(0, 0), (1, -16)]) is None and g.fit_shape([(4, 40), (2, 0)]) == (0, 40), "")
    check("shape_rule: `const D` and `<var> * c [+ d]`",
          (g.shape_rule("arg3", 0, 40), g.shape_rule("arg3", 8, -8), g.shape_rule("words", 16, 0))
          == ("const 40", "arg3 * 8 + -8", "words * 16"), "")
    d = os.path.join(work_dir(), "heap-shape")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "synsh.c")
    with open(path, "w") as f:
        f.write(SYNSH)
    exe = g.build_class("synsh~", "synsh_tilde_setup", path, [], work_dir(), extrt_obj())
    got = g.measure_heap_shape(exe, "synsh~", [], [], [(0, 0, 20)], ["a", "b"])
    m = re.fullmatch(r"arg0 clip 0 20 heap arg0 \* (\d+)(?: \+ (-?\d+))? ; words heap words \* (\d+)(?: \+ (-?\d+))?",
                     got)
    check("measure_heap_shape: a clipped float atom's term and the words' term", m is not None, got)
    if m:
        c, dd, cw, dw = int(m.group(1)), int(m.group(2) or 0), int(m.group(3)), int(m.group(4) or 0)
        base = g.flag_heap(exe, "synsh~", "", 48000)
        over = [n for n in range(-2, 26) if g.flag_heap(exe, "synsh~", str(n), 48000) - base > max(0, c * n + dd)]
        over += ["%d words" % k for k in range(1, 15)
                 if g.flag_heap(exe, "synsh~", " ".join(["a", "b"] * k), 48000) - base > max(0, cw * 2 * k + dw)]
        check("measure_heap_shape: each term bounds the heap at every count, past the measured words too",
              c == 8 and cw == 16 and not over, (got, over))
    try:
        got = g.measure_heap_shape(exe, "synsh~", [], [], [(0, 0, 10)], [])
    except g.Refused as e:
        got = "refused: " + str(e)
    check("measure_heap_shape refuses a clip the C does not hold, naming the atom",
          got.startswith("refused: heap_shape: `synsh~ 11` takes ") and "atom 0 is not truncated and clipped to 0..10"
          in got, got)
    got = g.measure_heap_shape(exe, "synsh~", [], [], [], ["zz"])
    check("measure_heap_shape: a word that adds nothing writes no term", got == "", got)


# SYNLV renamed, its constructor writing through a null pointer at a negative creation atom
SYNNEG = SYNLV.replace("synlv", "synneg").replace(
    "    (void)s;\n", "    (void)s;\n    for (i = 0; i < ac; i++) if (atom_getfloat(av + i) < 0) *(volatile int *)0 = 1;\n")


def test_survey():
    """`--survey` and the `letvalues` parser it reads descriptors with: each range form and the values in it; an entry
    that is none refused, naming it; `parse_letvalues` the inverse of `letvalue_ranges` on the grid's pieces (a grid
    value is in the written ranges iff its lets are the base's); a `variadic table`'s rows and `letvalues` as pdlang's
    `check_shape` reads them; and the survey of a synthetic library: synlv~, described with its `letvalues` line, has
    no shape pdlang neither builds nor refuses; synneg~, described without one, has lets other than its lines' at
    `1 2 3` and crashes at a negative atom."""
    for text, inside, outside in (("2", (2,), (1.99, 2.01)), ("<2", (-100, 1.99), (2, 3)), ("<=2", (-100, 2), (2.01,)),
                                  ("1..<2", (1, 1.5), (0.99, 2)), ("1..<=2", (1, 2), (0.99, 2.01)),
                                  ("1<..<2", (1.01, 1.99), (1, 2)), ("1<..<=2", (1.01, 2), (1, 2.01)),
                                  ("-1.5..<0.5", (-1.5, 0), (-1.51, 0.5))):
        r = g.parse_let_range(text)
        ok = r is not None and all(g.in_let_range(r, x) for x in inside) and not any(g.in_let_range(r, x) for x in outside)
        check("parse_let_range: `%s`" % text, ok, r)
    for text in ("2..<2", "3..<=2", "2<..<=2", "", "x", "<", "1..2", "inf", "<nan", "1_0"):
        check("parse_let_range: `%s` is no range" % text, g.parse_let_range(text) is None, g.parse_let_range(text))
    for value, want in (("arg0=2..<1", "`arg0=2..<1`: `2..<1` is not a value or a non-empty range"),
                        ("arg0=<2 argx=1", "`argx=1` is not `arg<i>=<range>"), ("arg0", "`arg0` is not `arg<i>="),
                        ("arg0=<2,<3", "`arg0=<2,<3`: the range `<3` is not above the one before it"),
                        ("arg0=<=2,2..<3", "the range `2..<3` is not above the one before it"),
                        ("arg1=<2 arg0=<1", "`arg0=<1`: the entries are not ascending"), ("arg0=", "`arg0=`: `` is not")):
        try:
            got = g.parse_letvalues(value)
        except g.Refused as e:
            got = str(e)
        check("parse_letvalues refuses `%s`" % value, isinstance(got, str) and want in got, got)
    check("parse_letvalues: two entries", g.parse_letvalues("arg0=<3 arg2=<1,2..<=8")
          == [(0, [(None, (3.0, False))]), (2, [(None, (1.0, False)), ((2.0, True), (8.0, True))])])
    ks, e = g.LETVALUE_INTS, g.LETVALUE_EPS
    grid = [g.LETVALUE_LOW, ks[0] - e] + [x for k in ks for x in (k, k + e, k + 1 - e) if x <= ks[-1]]
    for f, base in ((lambda v: max(1, int(v)), 1), (lambda v: max(2, int(v)), 2), (lambda v: max(2, math.ceil(v)), 2),
                    (lambda v: 1 if int(v) == 1 else 2, 2), (lambda v: max(1, int(v)), 2),
                    (lambda v: max(1, math.ceil(v)), 3), (lambda v: 0 if v == 8 else 1, 0),
                    (lambda v: 0 if v < 0 else (1 if v <= 3 else 2), 1), (lambda v: int(v) % 2, 0)):
        text = g.letvalue_ranges(g.letvalue_pieces(f, "atom 0's values"), base)
        entries = g.parse_letvalues("arg0=" + text)
        bad = [v for v in grid if g.letvalues_build(entries, [g.value_text(v)]) != (f(v) == base)]
        check("parse_letvalues inverts letvalue_ranges: `%s`" % text, not bad, bad)
    check("letvalues_build: an entry past the instance's atoms is not checked, one it has is",
          g.letvalues_build(g.parse_letvalues("arg1=<2"), ["5"]) and not g.letvalues_build(g.parse_letvalues("arg1=<2"),
                                                                                           ["5", "2"]))
    d = dict(inlets="c", outlets="c", creation="A_GIMME",
             variadic="table [-] in c out c ; [1] in c out c ; [1 2] in c c out c ; [-in] in c c c out c")
    got = [g.survey_builds(d, a) for a in ([], ["1"], ["7"], ["1", "2"], ["1", "2", "3"])]
    check("survey_builds: a `variadic table` row of as many float atoms with the lines' lets",
          got == [True, True, True, False, False], got)
    check("survey_builds: a typed constructor's extra atoms are dropped",
          g.survey_builds(dict(d, creation="A_DEFFLOAT"), ["1", "2", "3"]), "")
    check("survey_shapes: 49 shapes", len(g.survey_shapes()) == 49 and g.survey_shapes()[:3] == ["", "1", "1 2"]
          and "1 1 -1" in g.survey_shapes() and "1 1 1 1 2.5" in g.survey_shapes(), g.survey_shapes())
    lets = {"1 2 3": "ss/ss", "1 -1": "crashed under the externals runtime (exit -11)", "2": None}
    got = g.survey_class(dict(inlets="s s", outlets="s", letvalues="arg0=<2"), lambda s: lets.get(s, "ss/s"),
                         ["", "1 2 3", "1 -1", "2", "3"])
    check("survey_class: the shapes pdlang builds whose lets differ or that crash",
          got == ["[1 2 3] ss/ss", "[1 -1] crashed under the externals runtime (exit -11)"], got)
    w = os.path.join(work_dir(), "survey")
    os.makedirs(w, exist_ok=True)
    for name, text in (("synlv", SYNLV), ("synneg", SYNNEG)):
        with open(os.path.join(w, name + ".c"), "w") as f:
            f.write(text)
    p = os.path.join(w, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % os.path.join(g.EXT, "src", "pd") + "letvalues synlv~\n"
                + "synlv~ | synlv_tilde_setup | synlv.c | synlv.c | BSD-3 | signal | 0 | -\n"
                + "synneg~ | synneg_tilde_setup | synneg.c | synneg.c | BSD-3 | signal | 0 | -\n")
    out = os.path.join(w, "out")
    r = gen_text("survey-desc", ["--manifest", p, "--out", out])
    check("--survey: the synthetic library's descriptors", r.returncode == 0, r.stdout[-400:])
    r = gen_text("survey", ["--survey", "--manifest", p, "--desc-dir", out])
    lines = r.stdout.splitlines()
    neg = [ln for ln in lines if ln.startswith("synneg~ ")]
    check("--survey: one line, synneg~'s, its lets at `1 2 3` and its crash at `-1` named", r.returncode == 0
          and not any(ln.startswith("synlv~") for ln in lines) and len(neg) == 1
          and "[1 2 3] ss/ss" in neg[0] and "[-1] crashed under the externals runtime" in neg[0], r.stdout)
    check("--survey: the summary line", lines[-1:] == ["survey: 2 described classes, 49 shapes each, 1 with lets pdlang "
                                                       "neither refuses nor builds (1 crashing): synneg~"], r.stdout)
    r = gen_text("survey-usage", ["--survey", "--desc-dir", out])
    check("--survey without --manifest is refused", r.returncode == 2 and "--survey needs --manifest" in r.stdout,
          r.stdout)


SYNROW = r'''#include "m_pd.h"
static t_class *synrow_class;
typedef struct _synrow { t_object x_obj; int x_n; t_atom *x_at; t_outlet **x_outs; } t_synrow;
static void synrow_bang(t_synrow *x)
{
    int k;
    for (k = 0; k < x->x_n; k++) outlet_bang(x->x_outs[k]);
}
static void synrow_float(t_synrow *x, t_floatarg f)
{
    int k;
    for (k = 0; k < x->x_n; k++)
        if (x->x_at[k].a_type == A_FLOAT && x->x_at[k].a_w.w_float == (int)f) outlet_float(x->x_outs[k], f);
}
static void *synrow_new(t_symbol *s, int ac, t_atom *av)
{
    t_synrow *x = (t_synrow *)pd_new(synrow_class);
    int k, n = ac ? ac : 2;
    (void)s;
    x->x_n = n;
    x->x_at = (t_atom *)getbytes(n * sizeof(t_atom));
    x->x_outs = (t_outlet **)getbytes(n * sizeof(t_outlet *));
    for (k = 0; k < n; k++) {
        if (ac) x->x_at[k] = av[k];
        else SETFLOAT(&x->x_at[k], k);
        x->x_outs[k] = outlet_new(&x->x_obj, &s_float);
    }
    return x;
}
static void synrow_free(t_synrow *x)
{
    freebytes(x->x_at, x->x_n * sizeof(t_atom));
    freebytes(x->x_outs, x->x_n * sizeof(t_outlet *));
}
void synrow_setup(void)
{
    synrow_class = class_new(gensym("synrow"), (t_newmethod)synrow_new, (t_method)synrow_free, sizeof(t_synrow), 0,
                             A_GIMME, 0);
    class_addbang(synrow_class, synrow_bang);
    class_addfloat(synrow_class, synrow_float);
}
'''


def test_tablelets():
    """`--tablelets` (a manifest's `tablelets` line) measures each vector of other lets than the first's: on synrow, an
    outlet per creation atom, a `variadic table` row with its heap and sends, a `*` a float or a name, the row of the
    first vector's lets left as the lines give it, and the format line TABLE_LETS_FORMAT. Refused: a class whose lets
    its atom's value sets (synrt), one whose vectors all have one shape, and one listed with `letvalues`. The helpers
    `row_variants`, `table_rows`, `survey_row`, `survey_expect`."""
    check("row_variants: the rotations, 100 at each atom, each of ROW_FLOATS, a symbol atom left",
          g.row_variants("1 a") == ["1 a", "2 a", "100 a", "0 a", "-1 a", "2.5 a"], g.row_variants("1 a"))
    got = g.row_variants("* *")
    check("row_variants: a `*` at floats, at names and at both in turn",
          {"1 2", "2 1", "100 0", "0 100", "x pdlang-b", "x 2", "1 pdlang-b"} <= set(got) and "*" not in " ".join(got), got)
    value = "table [-] in c out c c ; [1] in c out c heap 24 sends bang=0:1 ; [* *] in c out c c ; [1 a 2] in c out c c c"
    check("table_rows: which atoms a float matches, the lets, and whether the row has parts",
          g.table_rows(value) == [([], "c/cc", False), ([True], "c/c", True), ([True, True], "c/cc", False),
                                  ([True, False, True], "c/ccc", False)], g.table_rows(value))
    d = dict(creation="A_GIMME", inlets="c", outlets="c c", variadic=value)
    got = [g.survey_expect(d, a) for a in ([], ["7"], ["1", "2"], ["1", "2", "3"])]
    check("survey_expect: a row with parts gives its lets, one of the lines' lets the lines', no row None",
          got == ["c/cc", "c/c", "c/cc", None], got)
    w = work_dir()
    paths = {}
    for stem, text in (("synrow", SYNROW), ("synrt", SYNRT)):
        paths[stem] = os.path.join(w, stem + ".c")
        with open(paths[stem], "w") as f:
            f.write(text)
    row = ["--class", "synrow", "--setup", "synrow_setup", "--src", paths["synrow"]]
    r = gen_text("synrow", row + ["--tablelets", "--args", "", "--args", "*", "--args", "* *", "--args", "* * *"])
    one = "sends bang=0:1 float=0:1"
    three = "sends bang=0:1,1:1,2:1 float=0:1,1:1,2:1"
    lines = dict(ln.split(None, 1) for ln in r.stdout.splitlines() if " " in ln)
    want = ("table [-] in c out c:float c:float ; [*] in c out c:float heap 32 %s ; [* *] in c out c:float c:float ; "
            "[* * *] in c out c:float c:float c:float heap 80 %s" % (one, three))
    check("tablelets: synrow's rows, each of other lets with its own heap and sends", r.returncode == 0
          and lines.get("variadic") == want and lines.get("format") == str(g.TABLE_LETS_FORMAT)
          and lines.get("heap_ctor") == "const 48", r.stdout)
    plain = gen_text("synrow-plain", row + ["--args", "", "--args", "1", "--args", "1 2 3"])
    check("tablelets: without the option the rows have no parts and the format is as before", plain.returncode == 0
          and " heap " not in plain.stdout.split("variadic", 1)[1].splitlines()[0]
          and not plain.stdout.startswith("format             %d" % g.TABLE_LETS_FORMAT), plain.stdout)
    rt = ["--class", "synrt", "--setup", "synrt_setup", "--src", paths["synrt"], "--tablelets"]
    for name, args, want in [
            ("value", rt + ["--args", "", "--args", "1", "--args", "1 2"], "the values of its creation atoms, not their kinds"),
            ("one shape", row + ["--tablelets", "--args", "", "--args", "1 2"], "no vector gives it lets other than the first's"),
            ("letvalues", rt + ["--letvalues"], "under both `tablelets` and `letvalues`")]:
        r = gen_text("synrow-" + name, args)
        check("tablelets refuses: %s" % name, r.returncode != 0 and want in r.stdout, r.stdout[-600:])


def test_survey_letshapes():
    """`--survey` reads a descriptor's `letshapes` rows: at a value of a row the instance's lets are compared with the
    row's (`survey_expect`), at the lines' values with the lines', and a refused value is skipped; a row that is none is
    refused naming it. The survey of a synthetic library: synls~ and synrt, described with their `letshapes` lines,
    have no shape whose lets are not their descriptor's; synls~ with a row's outlets tampered is named at that row's
    values."""
    d = dict(inlets="s s s", outlets="s", letvalues="arg0=<2",
             letshapes="arg0=2..<3 in s s s s s out s s heap 48 scalars 4=ctor ; arg0=4 in s out heap 0")
    got = [g.survey_expect(d, a) for a in ([], ["1"], ["2"], ["2.5"], ["3"], ["4"], ["4", "7"], ["1", "2"])]
    check("survey_expect: a row's lets at its values, the lines' at theirs, None where pdlang refuses",
          got == ["sss/s", "sss/s", "sssss/ss", "sssss/ss", None, "s/", "s/", "sss/s"], got)
    for value in ("arg0=2..<3 in s out", "arg0=x in s out s heap 1", "argx=2 in s out s heap 1"):
        try:
            got = g.letshape_rows(value)
        except g.Refused as e:
            got = str(e)
        check("letshape_rows refuses `%s`" % value, isinstance(got, str) and "its `letshapes` row `%s` is not" % value
              in got, got)
    w = os.path.join(work_dir(), "survey-ls")
    os.makedirs(w, exist_ok=True)
    for name, text in (("synls", SYNLS), ("synrt", SYNRT)):
        with open(os.path.join(w, name + ".c"), "w") as f:
            f.write(text)
    p = os.path.join(w, "manifest.txt")
    with open(p, "w") as f:
        f.write(MANIFEST_HEAD % os.path.join(g.EXT, "src", "pd") + "letvalues synls~\nletshapes synls~\n"
                + "letvalues synrt\nletshapes synrt\n"
                + "synls~ | synls_tilde_setup | synls.c | synls.c | BSD-3 | signal | 0 | -\n"
                + "synrt | synrt_setup | synrt.c | synrt.c | BSD-3 | control | 0 | -\n")
    out = os.path.join(w, "out")
    r = gen_text("survey-ls-desc", ["--manifest", p, "--out", out])
    check("--survey: the synthetic library's descriptors, with their `letshapes` lines", r.returncode == 0
          and all("letshapes " in open(os.path.join(out, n + ".desc")).read() for n in ("synls~", "synrt")),
          r.stdout[-400:])
    r = gen_text("survey-ls", ["--survey", "--manifest", p, "--desc-dir", out])
    check("--survey: no class with lets other than its rows' or its lines'", r.returncode == 0
          and r.stdout.splitlines()[-1:] == ["survey: 2 described classes, 49 shapes each, 0 with lets pdlang neither "
                                             "refuses nor builds (0 crashing)"], r.stdout)
    desc = os.path.join(out, "synls~.desc")
    text = open(desc).read()
    with open(desc, "w") as f:
        f.write(text.replace("out s s heap", "out s heap"))
    r = gen_text("survey-ls-tampered", ["--survey", "--manifest", p, "--desc-dir", out])
    hit = [ln for ln in r.stdout.splitlines() if ln.startswith("synls~ ")]
    check("--survey: a tampered row is named at its values", r.returncode == 0 and len(hit) == 1
          and " letvalues letshapes: " in hit[0] and "[2] sssss/ss" in hit[0] and "[2.5] sssss/ss" in hit[0]
          and "[3]" not in hit[0], r.stdout)


def part_names(text):
    """The `test_*` functions a module's text defines, in its order. Read from the text, not the module: there a second
    function of one name silently replaces the first."""
    names = re.findall(r"^def (test_\w+)\(", text, re.M)
    twice = sorted({n for n in names if names.count(n) > 1})
    if twice:
        raise ValueError("defined twice, so the first never runs: " + ", ".join(twice))
    return names


END = "end of part: %d checks, %d failed"
END_LINE = re.compile(r"^end of part: (\d+) checks, (\d+) failed\n\Z", re.M)


def child(name, runtime):
    """Run one function in this process; the last line printed is END, by which the parent knows it came to its end."""
    _extrt.append(runtime)
    try:
        globals()[name]()
    except AssertionError as e:
        check(name, False, e)
    except (Exception, SystemExit) as e:
        traceback.print_exc(file=sys.stdout)
        check(name, False, repr(e))
    print(END % (checks, fails))
    return 1 if fails else 0


def run_part(name, runtime):
    """Run one function in a process of its own; returns its output, checks, failures and seconds."""
    d = os.path.join(g.scratch(), "parts", name)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    t0 = time.time()
    r = subprocess.run([sys.executable, "-u", os.path.abspath(__file__), "--part", name, runtime],
                       env=dict(os.environ, SCRATCH_DIR=d), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                       stderr=subprocess.STDOUT, universal_newlines=True, errors="replace")
    out, end, why = r.stdout, END_LINE.search(r.stdout), None
    if end:
        out, n, bad = out[:end.start()], int(end.group(1)), int(end.group(2))
    else:
        n, bad = len(re.findall("^(?:PASS|FAIL) ", out, re.M)), len(re.findall("^FAIL ", out, re.M))
    if r.returncode < 0:
        why = "killed by signal %d after %d checks" % (-r.returncode, n)
    elif not end:
        why = "stopped before its end, exit %d after %d checks" % (r.returncode, n)
    elif r.returncode != (1 if bad else 0):
        why = "exit %d after its end" % r.returncode
    elif not n:
        why = "it made no check"
    if why:
        out += "%sFAIL %s -- %s\n" % ("" if not out or out.endswith("\n") else "\n", name, why)
        n, bad = n + 1, bad + 1
    return out, n, bad, time.time() - t0


def run_parts(names, runtime, jobs, write):
    """Run the functions, `jobs` at a time, and write each one's output whole, in the order of `names`; returns the
    checks made, those failed and the slowest function with its seconds."""
    total = failed = 0
    slowest = (0.0, "none")
    with ThreadPoolExecutor(jobs) as ex:
        for name, (out, n, bad, secs) in zip(names, ex.map(lambda name: run_part(name, runtime), names)):
            write(out)
            total, failed, slowest = total + n, failed + bad, max(slowest, (secs, name))
    return total, failed, slowest


def planted_slow():
    check("planted: first of two", True)
    time.sleep(0.5)
    check("planted: second of two", True)


def planted_fail():
    check("planted: a false check", False, "its detail")


def planted_raise():
    check("planted: before the exception", True)
    raise KeyError("planted")


def planted_exit():
    check("planted: before the exit", True)
    os._exit(0)


def planted_sys_exit():
    sys.exit("planted")


def planted_kill():
    check("planted: before the signal", True)
    os.kill(os.getpid(), signal.SIGKILL)


def planted_silent():
    pass


def test_parts():
    """The runner of this file's functions: a false check, an exception, an exit, a signal and a function of no check
    each fail the run by name, the output keeps the functions' order, and no function defined is left out."""
    names = ["planted_slow", "planted_fail", "planted_raise", "planted_exit", "planted_sys_exit", "planted_kill",
             "planted_silent"]
    outs = []
    total, failed, slowest = run_parts(names, extrt_obj(), 4, outs.append)
    lines = [ln for ln in "".join(outs).splitlines() if ln.startswith(("PASS", "FAIL"))]
    want = [["PASS planted: first of two", "PASS planted: second of two"],
            ["FAIL planted: a false check -- its detail"],
            ["PASS planted: before the exception", "FAIL planted_raise -- KeyError('planted'"],
            ["PASS planted: before the exit", "FAIL planted_exit -- stopped before its end, exit 0 after 1 checks"],
            ["FAIL planted_sys_exit -- SystemExit('planted'"],
            ["PASS planted: before the signal", "FAIL planted_kill -- killed by signal 9 after 1 checks"],
            ["FAIL planted_silent -- it made no check"]]
    flat = [ln for part in want for ln in part]
    check("parts: a false check, an exception, an exit, a signal and no check each fail by name, in the functions' order",
          len(lines) == len(flat) and all(a.startswith(b) for a, b in zip(lines, flat)), lines)
    check("parts: the checks and failures of every function are counted", (total, failed) == (len(flat), 6), (total, failed))
    check("parts: the slowest function is named", slowest[1] == "planted_slow", slowest)
    check("parts: every test function of a text is listed, in its order",
          part_names("def test_b():\n    pass\n\n\ndef helper():\n    pass\n\n\ndef test_a(x=None):\n    pass\n")
          == ["test_b", "test_a"], "")
    try:
        got = part_names("def test_a():\n    pass\n\n\ndef test_a():\n    pass\n")
    except ValueError as e:
        got = str(e)
    check("parts: a function defined twice is refused", got == "defined twice, so the first never runs: test_a", got)


def main():
    t0 = time.time()
    jobs = int(os.environ.get("PDLANG_DESCGEN_JOBS") or min(4, os.cpu_count() or 1))
    with open(os.path.abspath(__file__)) as f:
        names = part_names(f.read())
    total, failed, (secs, slowest) = run_parts(names, extrt_obj(), jobs, sys.stdout.write)
    print("%d failed" % failed if failed else "all passed")
    print("test_ext_descgen wall time: %.0f s (%d checks in %d functions, %d at a time; the slowest %s, %.0f s)"
          % (time.time() - t0, total, len(names), jobs, slowest, secs))
    return 1 if failed else 0


if __name__ == "__main__":
    if not os.environ.get("SCRATCH_DIR"):
        sys.exit("test_ext_descgen: set SCRATCH_DIR")
    sys.exit(child(*sys.argv[2:]) if sys.argv[1:2] == ["--part"] else main())
