#!/usr/bin/env python3
"""Publishing lint: no cited commit of this repository, no gone suite-tool path, no development-process vocabulary.

  python3 ci/publint.py [--root DIR] [--known FILE] [--print-known]

AGENTS.md section 3: nothing outside `ci/` and AGENTS.md names the development process, nothing cites a commit hash
of this repository or a path that is gone from the tree; outside commits are cited by their own hash. The tree is
walked on disk (git cannot read a linked worktree's metadata inside the container), so "not a commit of this
repository" is checked as "not an outside commit OUTSIDE (or a pin) lists": the repository's own history is never
cited. The root defaults to this script's repository.

Text read:
  docs          `*.md` outside `ci/` (AGENTS.md not read), every line
  comments      every file's comments, as ci/commentlint.py reads them (`.rs`, `.c`, `.h`, Python, `#` comments)
  source lines  every line of a source file outside `ci/` (`.rs`, `.c`, `.h`, Python, shell, make, ...): its
                string literals, help and report texts; read for `loop` only
  data headers  the `#` lines of `.txt` / `.tsv` files outside `ci/`; read for `loop` only
Other data files (`.pd`, `.json`, `.ll`, `.out`, ...) are not read: they are inputs and outputs under test.

Categories (docs and comments for `hash` / `rmpath`, every text read outside `ci/` and AGENTS.md for `loop`):
  hash    a 7-12 or 40 character lowercase hex token holding a digit and a letter (a commit-like token; not one
          glued to a word, a `-`, a `.`, `0x` or `#`, nor a file name's stem, `d84dacab.pd`) that is not a prefix of
          an outside commit: OUTSIDE, the pins of `ci/*.pin` and `ci/Dockerfile`'s `ARG <NAME>=<hex>` lines (a
          40-hex commit or a 64-hex sha256)
  rmpath  a path under `tests/tools/`, `tests/corpus/`, `tests/fixtures/` or `tests/baselines/` that names no file or
          folder under the root; a placeholder (`<mode>`, `*`, `{a,b}`, `$X`, `%`) and a path that another
          folder or a variable prefixes (`$SRC/tests/tools/...`) are skipped
  loop    the development process's vocabulary, the LOOP pattern below: its roles and their numbered names,
          cycle and issue numbers, its escalation, deliverable and operator-decision ids, its planning documents,
          its tool's name and state folder, its gates, evidence paths, its repository and the tools folder
          `pdlang-tools/`; "duty cycle", "cycles per sample" are no loop term (a number must follow the word)

Skipped: RULES below, each a file (and a token regex) with its reason; a rule that skips nothing is an error
(exit 2), so the list follows the tree. The KNOWN file (default `ci/publint-known.txt`, one
`path<TAB>category<TAB>token` line each) lists findings another change is removing: a known finding is counted,
not failed; a known line that no longer matches prints a `stale known` information line and does not fail.
`--print-known` prints every current finding as a KNOWN line (to stdout) and exits 0.

Prints one `path:line: category: token: text` line per finding, then
`publint: files=<n> hits=<h> known=<k> stale=<s>`. Exit 0 iff h=0; 2 on a bad argument or a stale rule.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import commentlint  # noqa: E402

# Outside commits a doc or comment may cite (prefix-matched): (hash, project).
OUTSIDE = [
    ("f009fd8d7b537e209e09898d487fdf1bf547da2b", "Pd 0.56-5's source"),
    ("6fa166d06370833ccb97e851cf78d7d43532194a", "hvcc's checkout (tests/PROVENANCE)"),
    ("ea4610c", "pd-else's source"),
    ("9bc7fd1", "pd-cyclone's source"),
    ("45562f8f", "OwlProgram feature/pdlang"),
    ("e4d9ccd", "OwlProgram (the pdlang.mk / compile.mk the OWL builds copy)"),
    ("75381de", "Pd master, 2026-10-29"),
    ("78a85f5", "midifile (the submodule hvcc's checkout lacks)"),
    ("7b2f97c", "OwlProgram feature/pdlang"),
    ("b995f4c", "OwlProgram master"),
    ("ab2fbcc2", "OwlProgram (its PdlangPatch.cpp)"),
    ("a9dfd8c", "OWL PatchLibrary"),
    ("2155e7d", "pdlang-else"),
    ("aa44783", "pdlang-else"),
    ("fecb1bd", "pdlang-cyclone"),
    ("2e6fb9d8ee0c", "wasi-libc (wasi-sdk 34.0)"),
    ("ebe5e8df1", "wasmtime 50.0.0"),
    ("e13ee988ce3d87a738dd8f3661d02223308c412a", "emscripten 6.0.13"),
    ("cfff1f8", "OwlProgram feature/pdlang (the operator's ctx ABI 3 wrapper)"),
    ("a936ec2", "pd-else (the operator's OWL1 build)"),
]

# Findings that stay, each with its reason: (path, category, token regex or None for any, reason).
_DRIVER_FILTER = "the driver's filter that strips planning ids from diagnostics: its test inputs"
_DEVX_JUDGE = "the DevX suite's model judge, not a development role"
RULES = [
    ("ci/run.sh", "rmpath", r"tests/fixtures/irlint/known\.txt",
     "the irlint tier's optional known list, read when present"),
    ("ci/test_commentlint.py", "rmpath", r"tests/tools/keyed\.py", "a file of the self-test's fake tree"),
    ("crates/pdlang-driver/src/driver/diag_refs_tests.rs", "loop", None, _DRIVER_FILTER),
    ("crates/pdlang-codegen/src/lower/delay/pdorder_tests.rs", "loop", r"B-OP3",
     "a planning-style id the test checks never reaches an emitted name"),
    ("devx/README.md", "loop", r"[Tt]he judge", _DEVX_JUDGE),
    ("devx/run_devx.py", "loop", r"[Tt]he judge", _DEVX_JUDGE),
    ("devx/test_run_devx.py", "loop", r"[Tt]he judge", _DEVX_JUDGE),
    ("devx/judge/judge_prompt.md", "loop", r"[Tt]he judge", _DEVX_JUDGE),
    ("devx/judge/rubric.md", "loop", r"[Tt]he judge", _DEVX_JUDGE),
    ("docs/PROPOSAL-DEVX-SUITE.md", "loop", r"[Tt]he judge", _DEVX_JUDGE),
]

# The lint's own files: their docstrings and tables spell out what it rejects.
SELF = {"ci/publint.py", "ci/test_publint.py"}

PRUNE = commentlint.PRUNE
PRUNE_PATHS = commentlint.PRUNE_PATHS
DATA_HEADERS = (".txt", ".tsv")
NOT_READ = tuple(e for e in commentlint.FORMATS_WITHOUT_COMMENTS if e not in (".md",) + DATA_HEADERS)
SOURCE_LOOP = (".rs", ".c", ".h", ".py", ".sh", ".mk", ".toml", ".yml", ".yaml", ".cfg", ".in")

HEX = re.compile(r"(?<![0-9A-Za-z_.#\\-])([0-9a-f]{7,40})(?![0-9A-Za-z_]|\.\w)")
RMPATH = re.compile(r"(?<![\w/.$-])tests/(?:tools|corpus|fixtures|baselines)/[\w./~<>*{}$%\[\]-]*")
LOOP = re.compile(
    r"\b(?:[Cc]ycles?|CYCLES?)[ -]?\d+|\bpre-cycle\b"
    r"|\bw\d+-[a-z][\w-]*|\b[Ww]orker ?\d+|\b[Ww]orker (?:task|session|report)s?\b|\b[Cc]urators?\b|\b[Pp]lanners?\b"
    r"|\b[Jj]udges? ?\d+|\b[Tt]he judge\b|\b[Jj]udge's\b|\b[Ee]ngineer \d+"
    r"|\bissue ?\d+\b|\bESC\d+\b|\bDEL\d+[ab]?\b|\bB-?OP\d+\b|\bD-OP\d+\b"
    r"|\b10km\b|\.10km\b|\bgate worker\b|\bgate validation\b|\bLOOP_SESSION\b|\bloop repo\b|\bevidence/"
    r"|\b(?:PLAN|GOALS|PROGRESS|BACKLOG|TASKS)\.md\b|\bpdlang-tools/")


class StaleRule(Exception):
    """A RULES entry that skips nothing."""


def pins(root):
    """(hash, project) of each pin: the hash lines of ci/*.pin, ci/Dockerfile's `ARG <NAME>=<40 hex>` lines."""
    out = []
    ci = os.path.join(root, "ci")
    for f in sorted(os.listdir(ci)) if os.path.isdir(ci) else []:
        if f.endswith(".pin"):
            for line in open(os.path.join(ci, f), encoding="utf-8"):
                if re.fullmatch(r"[0-9a-f]{40}", line.strip()):
                    out.append((line.strip(), f"ci/{f}"))
    dockerfile = os.path.join(ci, "Dockerfile")
    if os.path.isfile(dockerfile):
        for line in open(dockerfile, encoding="utf-8"):
            m = re.match(r"ARG (\w+)=([0-9a-f]{40}|[0-9a-f]{64})\s*$", line)
            if m:
                out.append((m.group(2), f"ci/Dockerfile {m.group(1)}"))
    return out


def outside(tok, table):
    return any(full.startswith(tok) or tok.startswith(full) for full, _ in table)


def hashes(text, table):
    for m in HEX.finditer(text):
        h = m.group(1)
        if not (7 <= len(h) <= 12 or len(h) == 40):
            continue
        if re.search(r"\d", h) and re.search(r"[a-f]", h) and not outside(h, table):
            yield h


def rmpaths(text, root):
    for m in RMPATH.finditer(text):
        p = m.group(0)
        cut = re.search(r"[<>*{}$%\[]", p)
        if cut:
            continue
        p = p.rstrip("./]")
        if p and not os.path.exists(os.path.join(root, p)):
            yield p


def file_findings(root, rel, src, table):
    """(line, category, token, text) of every finding in one file, before RULES and KNOWN."""
    out = []
    in_ci = rel.startswith("ci/")
    loop_scope = not in_ci and rel != "AGENTS.md"
    is_doc = rel.endswith(".md")
    if is_doc and (in_ci or rel == "AGENTS.md"):
        return out
    lines = src.splitlines()
    cited = lines if is_doc else [""] * len(lines)
    if not is_doc:
        for ln, text in commentlint.comments(rel, src):
            if 1 <= ln <= len(cited):
                cited[ln - 1] += " " + text if cited[ln - 1] else text
    for i, text in enumerate(cited):
        if text:
            out += [(i + 1, "hash", h, text) for h in hashes(text, table)]
            out += [(i + 1, "rmpath", p, text) for p in rmpaths(text, root)]
    if loop_scope:
        if is_doc:
            read = lines
        elif rel.endswith(DATA_HEADERS):
            read = [t if t.lstrip().startswith("#") else "" for t in lines]
        elif rel.endswith(SOURCE_LOOP) or os.path.basename(rel) == "Makefile" or src.startswith("#!"):
            read = lines
        else:
            read = cited
        for i, text in enumerate(read):
            for m in LOOP.finditer(text):
                out.append((i + 1, "loop", m.group(0), text))
    return sorted({f[:3]: f for f in out}.values(), key=lambda f: f[:3])


def files_under(root):
    for dp, dns, fns in os.walk(root):
        rel_dp = os.path.relpath(dp, root).replace(os.sep, "/")
        rel_dp = "" if rel_dp == "." else rel_dp + "/"
        dns[:] = sorted(d for d in dns if d not in PRUNE and f"{rel_dp}{d}" not in PRUNE_PATHS)
        for f in sorted(fns):
            yield f"{rel_dp}{f}"


def read_known(path):
    known = set()
    if path and os.path.isfile(path):
        for line in open(path, encoding="utf-8"):
            line = line.rstrip("\n")
            if line and not line.startswith("#"):
                parts = line.split("\t")
                if len(parts) == 3:
                    known.add(tuple(parts))
    return known


def run(root, known_path, out=None, print_known=False):
    """Lint the tree under root; print the findings (or, with print_known, the KNOWN lines) and the summary.
    Returns the number of failing findings; raises StaleRule when a RULES entry skips nothing."""
    out = out or sys.stdout
    table = OUTSIDE + pins(root)
    known = read_known(known_path)
    used_rules, used_known, current = set(), set(), set()
    nf = hits = nknown = 0
    report = []
    for rel in files_under(root):
        if rel in SELF or rel.endswith(NOT_READ) or rel == "Cargo.lock":
            continue
        try:
            with open(os.path.join(root, rel), encoding="utf-8") as fh:
                src = fh.read()
        except (UnicodeDecodeError, OSError):
            continue
        nf += 1
        for ln, cat, tok, text in file_findings(root, rel, src, table):
            rule = next((k for k, (p, c, rx, _) in enumerate(RULES)
                         if p == rel and c == cat and (rx is None or re.fullmatch(rx, tok))), None)
            if rule is not None:
                used_rules.add(rule)
                continue
            current.add((rel, cat, tok))
            if (rel, cat, tok) in known:
                used_known.add((rel, cat, tok))
                nknown += 1
                continue
            hits += 1
            report.append(f"{rel}:{ln}: {cat}: {tok}: {text.strip()[:160]}")
    stale_rules = [r for k, r in enumerate(RULES) if k not in used_rules]
    if stale_rules:
        raise StaleRule("\n".join(f"publint: stale rule (skips nothing): {p} {c} {rx}" for p, c, rx, _ in stale_rules))
    if print_known:
        for k in sorted(current):
            print("\t".join(k), file=out)
        return 0
    stale = sorted(known - used_known)
    for line in report:
        print(line, file=out)
    for p, c, t in stale:
        print(f"publint: stale known (no longer found, drop it with --print-known): {p}\t{c}\t{t}", file=out)
    print(f"publint: files={nf} hits={hits} known={nknown} stale={len(stale)}", file=out)
    return hits


def main(argv):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    known_path, print_known = None, False
    it = iter(argv)
    for a in it:
        if a in ("--root", "--known"):
            v = next(it, None)
            if v is None:
                print(f"publint: {a} needs a path", file=sys.stderr)
                return 2
            if a == "--root":
                root = v
            else:
                known_path = v
        elif a == "--print-known":
            print_known = True
        else:
            print(__doc__, file=sys.stderr)
            return 2
    if not os.path.isdir(root):
        print(f"publint: {root}: no such directory", file=sys.stderr)
        return 2
    if known_path is None:
        known_path = os.path.join(root, "ci", "publint-known.txt")
    try:
        hits = run(root, known_path, print_known=print_known)
    except StaleRule as e:
        print(e, file=sys.stderr)
        return 2
    return 0 if hits == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
