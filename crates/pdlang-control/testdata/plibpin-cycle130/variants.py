#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): edited copies of the five library patches, to pin a cause by a variant render (plibpd.py).

  python3 crates/pdlang-control/testdata/plibpin-cycle130/variants.py OUTDIR [NAME...]
writes OUTDIR/<NAME>/<SEO>/ (every .pd file of the patch folder, the library never written; a row is named by its
folder, so plibpd.py keys the variant by SEO) and OUTDIR/<NAME>.rows (its main file, for `ci/run.sh plibpd --rows`).
Each variant is a list of exact (file, old, new) replacements of whole text; each `old` must occur exactly COUNT times
(given) or the script stops. Pd's own output must not change (checked by the run: the pd side's peak and render are
compared with the base run's by cmp_pd.py). VARIANTS documents why each edit leaves Pd's behaviour unchanged.
"""
import sys
from pathlib import Path

LIB = Path("/work/crew/workspace/owl-patch-repos/PatchLibrary")
MAIN = Path(__file__).resolve().parent.parent.parent / "plib" / "main-files.txt"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import binbang  # noqa: E402
import rorder  # noqa: E402

RORDER = object()  # rorder.py's rewrite (needs every file of the patch and its main file)

REWRITE = object()  # (None, REWRITE, fn, 0): apply fn(text) -> (text, log) to every .pd file of the patch
BB = (None, REWRITE, binbang.rewrite, 0)


def taps(nobj, outs):
    """A tap edit for a root canvas of NOBJ objects that ends at EOF: append one [print P<src>_<outlet>] per
    (src, outlet) and its connection (Pd's audio unchanged; its print trace grows, compared with pdlang's)."""
    def fn(text):
        add = []
        for k, (s, o) in enumerate(outs):
            add.append(f"#X obj 0 {k * 20} print P{s}_{o};")
            add.append(f"#X connect {s} {o} {nobj + k} 0;")
        return text.rstrip("\n") + "\n" + "\n".join(add) + "\n", []
    return fn


FI_TAPS = [(85, 0), (5, 0), (5, 1), (26, 0), (25, 0), (25, 1), (27, 1), (28, 0), (28, 1), (29, 1), (32, 1),
           (2, 1), (24, 0), (23, 0), (59, 1), (61, 0), (87, 0), (65, 0), (78, 0), (44, 0), (45, 0), (84, 0)]

# name -> (seo, [(file, old, new, count)])
VARIANTS = {
    # binbang.py on every file (its docstring: Pd-equivalent by construction).
    "bb_Filtremolo": ("Filtremolo", [BB]),
    "bb_5_oscillator": ("5_oscillator", [BB]),
    "bb_Fascination_I": ("Fascination_I", [BB]),
    "bb_Liches_Brew_v1": ("Liches_Brew_v1", [BB]),
    "bb_ADSR": ("_LICH_ADSR_envelope", [BB]),
    # Fascination_I with print taps on the main patch's sequencer (88 root objects); the binbang rewrite as well.
    "ptap_FI": ("Fascination_I", [BB, ("_main_pluckstringfm.pd", REWRITE, taps(88, FI_TAPS), 0)]),
    # rorder.py (Pd's newest-first receiver order made explicit; Pd-equivalent by construction), then binbang.
    "ro_Fascination_I": ("Fascination_I", [(None, REWRITE, RORDER, 0)]),
    "robb_Fascination_I": ("Fascination_I", [(None, REWRITE, RORDER, 0), BB]),
    "robb_Liches_Brew_v1": ("Liches_Brew_v1", [(None, REWRITE, RORDER, 0), BB]),
    "robb_5_oscillator": ("5_oscillator", [(None, REWRITE, RORDER, 0), BB]),
    "robb_Filtremolo": ("Filtremolo", [(None, REWRITE, RORDER, 0), BB]),
    # Liches_Brew_v1: its two init tgls (97, 102; saved value 0, so Pd creates them at 0) lose the init flag (Pd:
    # created at 0 all the same, no load output), and each gets a NEW [loadbang] -> [f] -> tgl, the [f] mirroring the
    # tgl (tgl -> f right inlet; every change of a tgl's state is an output here: no `set`). Pd sends `loadbang` in
    # canvas object order: 79, 86 ([loadbang]s), 97, 102 (the tgls' init: output the CURRENT value, x_on); nothing
    # after 102 has a load action, so the new loadbangs 147, 149 (appended) run at 97's and 102's places, and the
    # [f] sends the tgl its own current value: the same output, the same state. Pd unchanged by construction.
    "tglinit": ("Liches_Brew_v1", [
        ("Liches_Brew_v1.pd", "tgl 15 1 empty empty empty 17 7 0 10 #fcfcfc #000000\n#000000 0 1;",
         "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000\n#000000 0 1;", 2),
        ("Liches_Brew_v1.pd", REWRITE, lambda t: (t.rstrip("\n") + "\n" + "\n".join([
            "#X obj 0 0 loadbang;", "#X obj 0 20 f;", "#X obj 100 0 loadbang;", "#X obj 100 20 f;",
            "#X connect 147 0 148 0;", "#X connect 148 0 97 0;", "#X connect 97 0 148 1;",
            "#X connect 149 0 150 0;", "#X connect 150 0 102 0;", "#X connect 102 0 150 1;"]) + "\n", []), 0)]),
    # Liches_Brew_v1 (147 root objects): print taps on its GUI / control values.
    "ptap_LB_tglinit": ("Liches_Brew_v1", [
        ("Liches_Brew_v1.pd", "tgl 15 1 empty empty empty 17 7 0 10 #fcfcfc #000000\n#000000 0 1;",
         "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000\n#000000 0 1;", 2),
        ("Liches_Brew_v1.pd", REWRITE, lambda t: (t.rstrip("\n") + "\n" + "\n".join([
            "#X obj 0 0 loadbang;", "#X obj 0 20 f;", "#X obj 100 0 loadbang;", "#X obj 100 20 f;",
            "#X connect 147 0 148 0;", "#X connect 148 0 97 0;", "#X connect 97 0 148 1;",
            "#X connect 149 0 150 0;", "#X connect 150 0 102 0;", "#X connect 102 0 150 1;"]) + "\n", []), 0),
        ("Liches_Brew_v1.pd", REWRITE, taps(151, [(98, 0), (100, 0), (103, 0), (105, 0), (29, 0), (0, 0),
                                                 (17, 0), (37, 0), (36, 0), (30, 0), (141, 0)]), 0)]),
    "ptap_LB": ("Liches_Brew_v1", [("Liches_Brew_v1.pd", REWRITE, taps(147, [
        (97, 0), (98, 0), (100, 0), (102, 0), (103, 0), (105, 0), (121, 0), (132, 0), (134, 0), (0, 0), (6, 0),
        (13, 0), (17, 0), (25, 0), (27, 0), (29, 0), (30, 0), (36, 0), (76, 0), (77, 0), (141, 0), (78, 0),
        (122, 0), (127, 0)]), 0)]),
    # A bang into [t f 0] outputs 0 on both outlets in Pd (trigger_list, argc 0 -> 0). [f] (value 0, never sent a
    # float here: only `s metrobang` bangs reach it) outputs its 0 on a bang too, and its one outlet feeds [sel 0]
    # exactly as [t f 0]'s left outlet did (the right outlet is unconnected). Pd unchanged by construction.
    "tbang0": ("_LICH_ADSR_envelope", [("lich_adsr.pd", "#X obj 971 -969 t f 0;", "#X obj 971 -969 f;", 1)]),
    # TAPS (Pd's render changes by design: they compare an inner signal). Filtremolo: dac~ left <- the tremolo
    # osc~ (object 14), dac~ right <- the tremolo gain (the +~ object 25).
    "ftap1": ("Filtremolo", [("Filtremolo.pd", "#X connect 52 0 0 0;", "#X connect 14 0 0 0;", 1),
                             ("Filtremolo.pd", "#X connect 16 0 0 1;", "#X connect 25 0 0 1;", 1)]),
    # Filtremolo: [t b f] (59) bangs [+] (58)'s left inlet; Pd outputs its stored left (binop1_bang). A new [f]
    # (object 91) holds what 58's only other left source (18, [+ 0.01]) sent, and the bang goes through it as a
    # float: Pd's [+] gets the value its x_f1 already holds, so Pd is unchanged by construction.
    "binbang": ("Filtremolo", [("Filtremolo.pd", "#X obj 401 162 metro 10;",
                                "#X obj 401 162 metro 10;\n#X obj 1000 300 f;", 1),
                               ("Filtremolo.pd", "#X connect 59 0 58 0;",
                                "#X connect 59 0 91 0;\n#X connect 91 0 58 0;\n#X connect 18 0 91 1;", 1)]),
}


def main():
    out = Path(sys.argv[1])
    names = sys.argv[2:] or list(VARIANTS)
    mains = dict(ln.split("\t")[:2] for ln in MAIN.read_text().splitlines() if "\t" in ln)
    for name in names:
        seo, edits = VARIANTS[name]
        src = LIB / seo
        dst = out / name / seo
        dst.mkdir(parents=True, exist_ok=True)
        texts = {p.name: p.read_text() for p in src.glob("*.pd")}
        for f, old, new, count in edits:
            if old is REWRITE:
                for g in ([f] if f else list(texts)):
                    fn = rorder.make(dict(texts), g, mains[seo]) if new is RORDER else new
                    texts[g], log = fn(texts[g])
                    for ln in log:
                        print(f"# {name}: {g}: {ln}", file=sys.stderr)
                continue
            got = texts[f].count(old)
            if got != count:
                sys.exit(f"{name}: {f}: {old!r} occurs {got} times, expected {count}")
            texts[f] = texts[f].replace(old, new)
        for f, t in texts.items():
            (dst / f).write_text(t)
        (out / f"{name}.rows").write_text(str(dst / mains[seo]) + "\n")
        print(dst / mains[seo])


if __name__ == "__main__":
    main()
