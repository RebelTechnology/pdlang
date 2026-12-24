#!/usr/bin/env python3
"""MEASURED construct inventory of every .pd the parser must read.

Read-only over its inputs. Writes into --out (default: the directory of this script):
  manifest.tsv     one row per distinct .pd file: path, sets, bytes, sha256 (the file
                   list the Rust driver `pdlex::tests::corpus_driver` reads)
  py_lex.tsv       per file: records / atoms / semis / commas as counted by THIS
                   script's independent Python port of Pd's binbuf_text (the Rust
                   lexer is cross-checked against it)
  counts.json      every construct count, per set and in total, with carrier files
  inventory.txt    the human summary (tables + the files that carry each rare class)

The file sets:
  hvcc-tests       <hvcc>/tests/pd/**/*.pd
  corpus           every patch tests/corpus/corpus.txt references (incl. `=>` variants and
                   the @anchors strings, extracted with sweep.py's own extractor)
  corpus-errors    the same for the error corpus `corpus-errors.txt` beside corpus.txt
  corpus-negative  the same for the negative corpus `corpus-negative.txt` beside corpus.txt
                   (the tree holds neither, so this script does not run on it as is; the
                   committed outputs are a record of the corpus it last read)
  hvcc-libs        <hvcc>/hvcc/interpreters/pd2hv/libs/**/*.pd (hvcc's own abstraction
                   library: the files an abstraction-loading parser must also read)
  owl              --owl-dir (a scratch snapshot of the OwlProgram / owl-patches .pd
                   files; the container does not mount those trees)

The lexer here is a direct port of Pd's `binbuf_text` (src/m_binbuf.c, quoted in
hvcc_quotes.txt): whitespace = space/tab/CR/LF; an unescaped `;` / `,` is its own atom
and ends the current one; `\\x` keeps x literally (and makes the atom a symbol); the
float state machine accepts [-]digits[.digits][e[+-]digits] and [-].digits...; a `$`
NOT preceded by a backslash and followed by a digit marks a dollar atom.  In a .pd file
Pd writes dollars escaped (`\\$1`), which binbuf_text keeps as the SYMBOL "$1" and
binbuf_restore later turns into A_DOLLAR / A_DOLLSYM; both spellings are counted.
"""
import argparse
import hashlib
import json
import os
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
if not os.environ.get("PDLANG_HVCC_SRC"):
    sys.stderr.write("inventory.py: PDLANG_HVCC_SRC (the hvcc checkout) is not set\n")
    sys.exit(2)
HVCC = Path(os.environ["PDLANG_HVCC_SRC"])
LIBS = HVCC / "hvcc" / "interpreters" / "pd2hv" / "libs"
# hvcc's library search order after the local dir + declared paths (PdParser.py:363-497)
LIB_ORDER = [("pd_converted", ".hv.json"), ("heavy_converted", ".hv.json"), ("pd", ".pd"),
             ("heavy", ".pd"), ("else", ".pd"), ("cyclone", ".pd"), ("", ".pd")]

sys.path.insert(0, str(REPO / "harness"))


# ---------------------------------------------------------------- Pd lexer (port)
def pd_lex(text: str):
    """Pd binbuf_text over a whole file. Returns a list of atoms
    (kind, raw, value, escapes) with kind in FLOAT SYMBOL DOLLAR DOLLSYM SEMI COMMA;
    `raw` is the source slice, `value` the unescaped text."""
    out = []
    i, n = 0, len(text)
    ws = " \n\r\t"
    while True:
        while i < n and text[i] in ws:
            i += 1
        if i >= n:
            break
        c = text[i]
        if c == ";":
            out.append(("SEMI", ";", ";", ()))
            i += 1
            continue
        if c == ",":
            out.append(("COMMA", ",", ",", ()))
            i += 1
            continue
        start = i
        buf = []
        fs = 0
        slash = lastslash = 0
        dollar = False
        escapes = []
        while True:
            c = text[i]
            i += 1
            lastslash, slash = slash, (c == "\\")
            if fs >= 0:
                digit = c.isdigit() and c.isascii()
                dot, minus = c == ".", c == "-"
                plusminus = minus or c == "+"
                expon = c in "eE"
                if fs == 0:
                    fs = 1 if minus else 2 if digit else 3 if dot else -1
                elif fs == 1:
                    fs = 2 if digit else 3 if dot else -1
                elif fs == 2:
                    fs = 4 if dot else 6 if expon else (2 if digit else -1)
                elif fs == 3:
                    fs = 5 if digit else -1
                elif fs == 4:
                    fs = 5 if digit else 6 if expon else -1
                elif fs == 5:
                    fs = 6 if expon else (5 if digit else -1)
                elif fs == 6:
                    fs = 7 if plusminus else 8 if digit else -1
                elif fs == 7:
                    fs = 8 if digit else -1
                elif fs == 8:
                    fs = 8 if digit else -1
            if not lastslash and c == "$" and i < n and text[i].isdigit() and text[i].isascii():
                dollar = True
            # Pd: `if (!slash) bufp++; else if (lastslash) { bufp++; slash = 0; }`
            if not slash:
                buf.append(c)
            elif lastslash:
                buf.append(c)
                slash = 0
            if lastslash:
                escapes.append(c)  # the character a backslash escaped
            if i >= n:
                break
            if not (slash or text[i] not in " \n\r\t,;"):
                break
        val = "".join(buf)
        raw = text[start:i]
        if fs in (2, 4, 5, 8):
            out.append(("FLOAT", raw, val, tuple(escapes)))
        elif dollar:
            ok = val.startswith("$") and len(val) > 1 and all(ch.isdigit() for ch in val[1:])
            out.append(("DOLLAR" if ok else "DOLLSYM", raw, val, tuple(escapes)))
        else:
            out.append(("SYMBOL", raw, val, tuple(escapes)))
    return out


def records_of(atoms):
    """Split at SEMI atoms (Pd's binbuf_eval message boundary). A trailing record
    with no `;` is returned with flag unterminated=True."""
    recs, cur = [], []
    for a in atoms:
        if a[0] == "SEMI":
            recs.append((cur, True))
            cur = []
        else:
            cur.append(a)
    if cur:
        recs.append((cur, False))
    return recs


# ---------------------------------------------------------------- file sets
def corpus_files(corpus: Path, anchor_dir: Path):
    import sweep  # read-only import: the corpus parser + anchor extractor the gate uses
    files = []
    for e in sweep.parse_corpus(corpus, anchor_dir):
        for k in ("pd", "variant"):
            if e.get(k):
                files.append(Path(e[k]))
    return files


def build_sets(owl_dir, anchor_dir):
    sets = {}
    sets["hvcc-tests"] = sorted((HVCC / "tests" / "pd").rglob("*.pd"))
    for name in ("corpus", "corpus-errors", "corpus-negative"):
        sets[name] = corpus_files(REPO / "harness" / f"{name}.txt", anchor_dir / name)
    sets["hvcc-libs"] = sorted(LIBS.rglob("*.pd"))
    sets["owl"] = sorted(Path(owl_dir).rglob("*.pd")) if owl_dir else []
    return sets


# ---------------------------------------------------------------- per-file analysis
NONFIN = re.compile(r"^[+-]?(inf|infinity|nan)$", re.I)


def resolve_abstraction(cls, local_dir: Path, decl_paths):
    """hvcc's lookup order (PdParser.find_abstraction_path + the lib chain)."""
    p = local_dir / f"{cls}.pd"
    if p.is_file():
        return "local", p
    for d in reversed(decl_paths):
        p = d / f"{cls}.pd"
        if p.is_file():
            return "declare-path", p
    for sub, ext in LIB_ORDER:
        p = (LIBS / sub / f"{cls}{ext}") if sub else (LIBS / f"{cls}{ext}")
        if p.is_file():
            return f"lib:{sub or '.'}", p
    return None, None


def analyse(path: Path, root_dir: Path):
    data = path.read_bytes()
    c = Counter()
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
        c["file:not-utf8"] += 1
    if any(b > 0x7F for b in data):
        c["file:non-ascii"] += 1
    if b"\r\n" in data:
        c["file:crlf"] += 1
    if b"\t" in data:
        c["file:tab"] += 1
    atoms = pd_lex(text)
    recs = records_of(atoms)
    c["records"] = len(recs)
    c["atoms"] = sum(len(r) for r, _ in recs)
    c["semis"] = sum(1 for a in atoms if a[0] == "SEMI")
    c["commas"] = sum(1 for a in atoms if a[0] == "COMMA")
    if recs and not recs[-1][1]:
        c["record:unterminated-tail"] += 1
    # physical-line facts (hvcc's get_pd_line works per physical line)
    lines = text.split("\n")
    multi = 0
    pending = False
    for li in lines:
        s = li.rstrip("\r")
        if not s:
            continue
        ends = s.endswith(";") and not s.endswith("\\;")
        if not ends:
            pending = True
        elif pending:
            multi += 1  # a record hvcc's get_pd_line had to join across lines
            pending = False
    c["record:multi-line"] = multi
    c["line:several-records"] = sum(
        1 for li in lines if len(re.findall(r"(?<!\\);", li)) > 1)
    c["line:double-space"] = sum(1 for li in lines if "  " in li)
    # raw escapes (source text)
    for esc, key in ((r"\,", "esc:\\,"), (r"\;", "esc:\\;"), (r"\$", "esc:\\$"),
                     ("\\\\", "esc:\\\\"), ("\\ ", "esc:\\space")):
        c[key] = text.count(esc)
    other = re.findall(r"\\([^,;$\\ ])", text)
    c["esc:other"] = len(other)
    depth = 0
    maxdepth = 0
    decl_paths = [root_dir]
    abst = []
    for r, _ in recs:
        if not r:
            c["record:empty"] += 1
            continue
        head = r[0][2]
        sel = r[1][2] if len(r) > 1 else ""
        vals = [a[2] for a in r]
        if head == "#N":
            c[f"rec:#N {sel}"] += 1
            if sel == "canvas":
                depth += 1
                maxdepth = max(maxdepth, depth)
        elif head == "#X":
            c[f"rec:#X {sel}"] += 1
            if sel == "restore":
                depth -= 1
                if len(vals) > 5 and vals[5] == "@hv_obj":
                    c["restore:@hv_obj"] += 1
                elif len(vals) > 4 and vals[4] == "pd":
                    c["restore:pd"] += 1
                elif len(vals) > 4 and vals[4] == "graph":
                    c["restore:graph"] += 1
                else:
                    c["restore:other"] += 1
            if sel == "declare":
                k = 2
                while k < len(vals):
                    flag = vals[k]
                    c[f"declare:{flag}"] += 1
                    if flag == "-path" and k + 1 < len(vals):
                        decl_paths.append((path.parent / vals[k + 1]).absolute())
                    k += 2
        elif head == "#A":
            c["rec:#A"] += 1
        else:
            c[f"rec:other {head}"] += 1
        # width suffix: hvcc RE_WIDTH `, f \d+$` on the record text; in atoms: COMMA f N at end
        if len(r) >= 3 and r[-3][0] == "COMMA" and r[-2][2] == "f" and r[-1][0] == "FLOAT" \
                and re.fullmatch(r"\d+", r[-1][1]):
            c["width:, f N"] += 1
            body = r[:-3]
        else:
            body = r
        inner_commas = sum(1 for a in body if a[0] == "COMMA")
        if inner_commas:
            c["comma:unescaped-in-record"] += inner_commas
        # $ args
        kind = "obj" if (head == "#X" and sel == "obj") else \
               "msg" if (head == "#X" and sel == "msg") else \
               f"{head} {sel}".strip()
        for pos, a in enumerate(body):
            v = a[2]
            if "$" in v and re.search(r"\$\d", v):
                where = kind
                if kind == "obj":
                    where = "obj-class" if pos == 4 else "obj-arg"
                tag = "$0" if re.search(r"\$0(?!\d)", v) else "$N"
                full = "whole" if re.fullmatch(r"\$\d+", v) else "embedded"
                escd = "escaped" if "\\$" in a[1] else "UNESCAPED"
                c[f"dollar:{tag}:{where}"] += 1
                c[f"dollar-form:{full}"] += 1
                c[f"dollar-spelling:{escd}"] += 1
        # float spellings (atom-level, Pd's rule)
        for a in body:
            raw, v = a[1], a[2]
            if a[0] == "FLOAT":
                if re.search(r"[eE]", raw):
                    c["float:exponent"] += 1
                if raw.startswith(".") or raw.startswith("-."):
                    c["float:leading-dot"] += 1
                if raw.endswith("."):
                    c["float:trailing-dot"] += 1
                if raw.startswith("-"):
                    c["float:negative"] += 1
            else:
                if NONFIN.match(v):
                    c["sym:inf/nan-text"] += 1
                if re.fullmatch(r"[+-]?0[xX][0-9a-fA-F]+", v):
                    c["sym:hex-text"] += 1
                if re.fullmatch(r"\+\d+(\.\d*)?([eE][+-]?\d+)?", v):
                    c["sym:plus-number-text"] += 1
                if re.fullmatch(r"-?\d+[eE]", v) or re.fullmatch(r"-?\d*\.\d*[eE][+-]?", v):
                    c["sym:broken-exponent"] += 1
        # abstraction references
        if kind == "obj" and len(vals) > 4:
            cls = vals[4]
            if "$" not in cls:
                where, p = resolve_abstraction(cls, path.parent, decl_paths)
                if where:
                    c[f"abstraction:{where}"] += 1
                    if not where.startswith("lib:"):
                        abst.append(cls)
                    else:
                        abst.append(f"{where}/{cls}")
    c[f"canvas-depth:{maxdepth}"] += 1
    if maxdepth >= 2:
        c["file:nested-canvas"] += 1
    return c, abst


def recorded(k):
    """A resolved path as the records hold it: `$PDLANG_HVCC_SRC/...` under the hvcc checkout, repo-relative in
    this repository, `$SCRATCH_DIR/...` under the scratch dir; `corpus_driver` expands them back."""
    for root, name in ((HVCC, "$PDLANG_HVCC_SRC/"), (REPO, ""), (os.environ.get("SCRATCH_DIR"), "$SCRATCH_DIR/")):
        if root:
            pre = str(Path(root).resolve()) + "/"
            if k.startswith(pre):
                return name + k[len(pre):]
    return k


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(HERE))
    ap.add_argument("--owl-dir", default=None)
    ap.add_argument("--anchor-dir", required=True)
    args = ap.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    sets = build_sets(args.owl_dir, Path(args.anchor_dir))
    files = {}
    for s, lst in sets.items():
        for f in lst:
            k = str(Path(f).resolve())
            files.setdefault(k, set()).add(s)
    missing = [k for k in files if not Path(k).is_file()]
    per_file = {}
    abst_names = Counter()
    for k in sorted(files):
        if k in missing:
            continue
        c, abst = analyse(Path(k), Path(k).parent)
        per_file[k] = c
        for a in abst:
            abst_names[a] += 1
    with open(out / "manifest.tsv", "w") as fh:
        fh.write("# path\tsets\tbytes\tsha256\n")
        for k in sorted(files):
            if k in missing:
                continue
            b = Path(k).read_bytes()
            fh.write(f"{recorded(k)}\t{','.join(sorted(files[k]))}\t{len(b)}\t{hashlib.sha256(b).hexdigest()}\n")
    with open(out / "py_lex.tsv", "w") as fh:
        fh.write("# path\trecords\tatoms\tsemis\tcommas\n")
        for k in sorted(per_file):
            c = per_file[k]
            fh.write(f"{recorded(k)}\t{c['records']}\t{c['atoms']}\t{c['semis']}\t{c['commas']}\n")
    # aggregate
    set_names = list(sets.keys()) + ["ALL"]
    agg = {s: Counter() for s in set_names}
    carriers = defaultdict(list)
    for k, c in per_file.items():
        for s in list(files[k]) + ["ALL"]:
            agg[s].update(c)
            agg[s]["files"] += 1
        for key, v in c.items():
            if v and key not in ("records", "atoms", "semis", "commas"):
                carriers[key].append(k)
    keys = sorted({key for a in agg.values() for key in a})
    json.dump({"sets": {s: dict(agg[s]) for s in set_names},
               "missing": [recorded(k) for k in missing],
               "carriers": {k: sorted(map(recorded, v)) for k, v in carriers.items()},
               "abstraction_classes": dict(abst_names)},
              open(out / "counts.json", "w"), indent=1, sort_keys=True)
    # human summary
    def short(p):
        p = str(p)
        for pre, rep in ((str(HVCC) + "/", "<hvcc>/"), (str(REPO) + "/", ""),
                         (str(args.anchor_dir) + "/", "<anchors>/"),
                         (str(args.owl_dir or "@@") + "/", "<owl>/")):
            p = p.replace(pre, rep)
        return p
    w = 22
    lines = ["# parser inventory (inventory.py; Pd binbuf_text rules)", ""]
    lines.append("sets: " + ", ".join(f"{s}={len(set(map(str, sets[s])))} entries" for s in sets))
    lines.append(f"distinct files: {len(per_file)}   missing referenced files: {len(missing)}")
    for m in missing:
        lines.append(f"  MISSING {short(m)}")
    lines.append("")
    hdr = f"{'construct':<34}" + "".join(f"{s[:15]:>16}" for s in set_names)
    lines.append(hdr)
    for key in ["files"] + [k for k in keys if k != "files"]:
        row = f"{key:<34}" + "".join(f"{agg[s][key]:>16}" for s in set_names)
        nf = len(carriers.get(key, []))
        if key not in ("files", "records", "atoms", "semis", "commas"):
            row += f"   ({nf} file{'s' if nf != 1 else ''})"
        lines.append(row)
    lines.append("")
    lines.append("## carriers of every class held by <= 12 files")
    for key in sorted(carriers):
        v = carriers[key]
        if key.startswith("canvas-depth:0") or key.startswith("canvas-depth:1"):
            continue
        if len(v) <= 12:
            lines.append(f"- {key}: " + ", ".join(short(x) for x in sorted(v)))
    lines.append("")
    lines.append("## abstraction classes referenced (resolved by hvcc's search order)")
    for name, n in sorted(abst_names.items(), key=lambda t: (-t[1], t[0])):
        lines.append(f"  {n:5d}  {name}")
    (out / "inventory.txt").write_text("\n".join(lines) + "\n")
    print("\n".join(lines[:6]))
    print(f"wrote {out}/inventory.txt counts.json manifest.tsv py_lex.tsv")


if __name__ == "__main__":
    main()
