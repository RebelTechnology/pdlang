#!/usr/bin/env python3
"""Comment lint: no development-process references in the comments of the project's sources.

  python3 ci/commentlint.py [--root DIR] [PATH...]

Comments and doc comments describe the current code (AGENTS.md section 3). This lint reads only comment text and
fails on references to the process that produced the code rather than to the code itself: development iterations
and the agents' roles and task names, the planning documents' decision and milestone ids, and the planning
documents themselves. PATHs (files or directories, relative to the root; default: SCOPE below) are walked on disk;
the root defaults to this script's repository.

Comment text read:
  .rs           `//`, `///`, `//!` and nested `/* */`; string literals (raw strings too) and char literals skipped
  .c / .h       `//` and `/* */`; string and char literals skipped
  .py, or a file whose first line names python: `#` comments and docstrings (a string standing as a statement)
  other text    the part of a line from a `#` that starts a word and stands outside quotes (.sh, .mk, Makefile, ...)
  data files    (FORMATS_WITHOUT_COMMENTS) not read
Code, string literals and identifiers are never read: a module or folder named after a topic and a number is no
comment.

Categories (each match fails the lint):
  cycle   the word `cycle` / `cycles` followed by a number (`cycle 12`, `Cycle-24`, `cycle123`) or `pre-cycle`;
          not a number glued to a name (`fm9-cycle73`), which is a path
  task    an agent's role or task name: `w1-topic`, `Worker 2`, `worker3`, `Curator`, `Planner`, `Judge 148`,
          `judge probe`, `this task`, `the task's`
  id      a decision, escalation, deliverable, goal, constraint-key, backlog or milestone id standing alone
          (`D12`, `D-OP3`, `ESC2`, `DEL4`, `G3`, `K2`, `B-OP1`, `B105`, `M19`); not a bracketed quote label `[D2]`,
          not either end of a label range `D1-D3`, not a CPU or FPU name (`Cortex-M4`, `M7`, `M4F`, `FPv5-D16`),
          and not a label the LABELS table gives to the file
  doc     a planning document by name (`PLAN.md`, `GOALS.md`, `PROGRESS.md`, `BACKLOG.md`, `TASKS.md`), the
          planning repository, its evidence folders or its state folder

Skipped (SKIP and FUNC_SKIP below, each entry with its reason):
  whole files   the golden cache key's inputs under tests/ (a comment edit re-renders goldens), this lint and its
                self-test, and the harness files the hvcc reference store keys by the hash of their whole text
                (harness/refcache.py, the native and emcc routes' scripts and the C mains the routes link)
  functions     in Python files, the module-level functions and classes the store keys by `inspect.getsource`
                (each route's `code_key` / `refcache_code_inputs` / `gen_facts` list) and the functions that build
                those keys: a finding inside such a definition (its decorators to its last line, the segment
                `inspect.getsource` returns) is not reported. A comment edit there re-keys the store (every hvcc
                reference is rebuilt), so those comments are cleaned together with a planned re-key.
A FUNC_SKIP name that is no longer defined at module level in its file, or a listed file missing under a linted
folder, is an error (exit 2), so the list follows renames instead of silently skipping nothing.

Prints one `path:line: category: text` line per match (the comment text, cut to 160 characters), then
`commentlint: files=<n> comment-lines=<c> hard=<h>`. Exit 0 iff h=0; 2 on a bad argument or a stale FUNC_SKIP.
"""
import ast
import io
import os
import re
import sys
import tokenize

# The roots the quick tier checks.
SCOPE = ["crates", "src", "ci", "examples", "tests", "harness", "devx"]

STORE_FILE = "in the hvcc reference store's keys as a whole file: a comment edit re-keys the store"
STORE_FUNC = "in the hvcc reference store's keys by inspect.getsource: a comment edit re-keys the store"
STORE_KEYFN = "builds an hvcc reference store key; cleaned with the keyed functions' re-key"

# Files the lint does not read, each with its reason: (path or folder prefix ending in `/`, or a glob over one
# folder's file names as `folder/*.ext`, reason).
SKIP = [
    ("tests/oracle/", "the oracle's sources are in every golden's cache key: a comment edit re-renders every golden"),
    ("tests/input.h", "a prerequisite of every golden, so in every golden's cache key"),
    ("tests/events.h", "a prerequisite of every golden, so in every golden's cache key"),
    ("tests/cases/*.mk", "the row files are in their goldens' cache keys"),
    ("ci/commentlint.py", "this lint: its own docstring and patterns spell out what it rejects"),
    ("ci/test_commentlint.py", "the lint's self-test: it describes the cases it plants"),
    ("harness/refcache.py", STORE_FILE),
    ("harness/harness.py", STORE_FILE),
    ("harness/emcc_oracle.py", STORE_FILE),
    ("harness/render_driver.c", STORE_FILE),
    ("harness/param_hv_main.c", STORE_FILE),
    ("harness/midi_hv_main.c", STORE_FILE),
    ("harness/midi_out_hv_main.c", STORE_FILE),
]

# Module-level definitions the lint does not read, in Python files: (path, names, reason). The keyed names are
# those the routes' key calls list (harness/fm_report.py `hvcc_probe_ref`, midi_vectors.py `midi_code_inputs`,
# param_vectors.py `param_code_inputs` and `hvcc_desc_ref`, plib/plib_report.py `probe_ref`,
# control_vectors.py `refcache_code_inputs`, sweep.py `gen_facts`).
FUNC_SKIP = [
    ("harness/control_vectors.py", ["run_hvcc", "judge_notifs", "TestCall", "_lines", "_no_core", "build_heavy",
                                    "hvcc_emcc_trace", "_run", "hvcc_ctl_ref"], STORE_FUNC),
    ("harness/control_vectors.py", ["refcache_code_inputs"], STORE_KEYFN),
    ("harness/midi_vectors.py", ["run", "lines", "hvcc_c", "hvcc_native", "hvcc_emcc", "_midi_fresh",
                                 "hvcc_midi_ref"], STORE_FUNC),
    ("harness/midi_vectors.py", ["midi_code_inputs"], STORE_KEYFN),
    ("harness/param_vectors.py", ["run_hvcc_pinned", "hvcc_build", "write_meta", "c_lit", "hvcc_emcc", "hvcc_seeds",
                                  "seed_boxes_deep", "structural_seed_order", "pd_records", "_f32_nums", "f32",
                                  "blocks_of", "decode_audio", "audio_raw", "pin_of", "_param_fresh", "hvcc_param_ref",
                                  "_desc_fresh", "hvcc_desc_ref"], STORE_FUNC),
    ("harness/param_vectors.py", ["param_code_inputs"], STORE_KEYFN),
    ("harness/fm_report.py", ["hvcc_result", "_probe_fresh", "hvcc_probe_ref"], STORE_FUNC),
    ("harness/plib/plib_report.py", ["_probe_fresh", "probe_ref"], STORE_FUNC),
    ("harness/sweep.py", ["hvcc_dead_fmas", "hvcc_name_free"], STORE_FUNC),
    ("harness/sweep.py", ["gen_facts"], STORE_KEYFN),
]

# Folders never walked: build output and caches, by name anywhere, and the suite's output folders by path.
PRUNE = {".git", "target", "__pycache__"}
PRUNE_PATHS = {"tests/build", "tests/golden"}

# Files that hold no comments the lint reads (data, patches, documents, renders).
FORMATS_WITHOUT_COMMENTS = (".md", ".pd", ".out", ".txt", ".tsv", ".json", ".ll", ".patch", ".wav", ".f32", ".events",
                            ".lcov", ".o", ".a", ".so", ".wasm", ".bin", ".png", ".svg", ".trace", ".info")

HARD = [
    ("cycle", re.compile(r"(?<![\w-])(?:[Cc]ycles?|CYCLES?)[ -]?\d+|\bpre-cycle\b")),
    ("task", re.compile(r"\bw\d+-[a-z][\w-]*|\b[Ww]orker ?\d+\b|\b[Ww]orker\d|\b[Cc]urator\b|\b[Pp]lanner\b"
                        r"|\b[Jj]udges? ?\d+|\b[Jj]udge probe|\b[Tt]his task\b|\b[Tt]he task's")),
    ("id", re.compile(r"(?<![\w\[-])(?:D\d{1,3}|D-OP\d+|ESC\d+|DEL\d+[ab]?|G[1-9]|K[1-8]|B-?OP\d+|B\d{2,3}"
                      r"|M(?![47]F?\b)\d{1,2})(?![\w\]-])")),
    ("doc", re.compile(r"\b(?:PLAN|GOALS|PROGRESS|BACKLOG|TASKS)\.md\b|\bloop repo\b|evidence/cycle|\.10km/")),
]

# Labels that look like ids but are defined by a document the file cites: (path, regex, where they are defined).
# An `id` match lying inside such a label is not a finding.
LABELS = [
    ("crates/pdlang-front/src/pdtree.rs", re.compile(r"\bD[1-3]N?\b"), "docs/DESIGN-parser.md defects D1-D3"),
    ("crates/pdlang-front/src/pdparse.rs", re.compile(r"\bD[1-3]N?\b"), "docs/DESIGN-parser.md defects D1-D3"),
    ("crates/pdlang-control/src/control/soundfiler_tests.rs", re.compile(r"\bB\d{1,2}\b"),
     "docs/DESIGN-soundfiler.md behaviours B1-..."),
    ("crates/pdlang-control/src/control/soundfiler.rs", re.compile(r"\bB\d{1,2}\b"),
     "docs/DESIGN-soundfiler.md behaviours B1-..."),
    ("crates/pdlang-codegen/src/lower/rt.rs", re.compile(r"\bM\d{2}\b"),
     "the quotes M01-M32 of crates/pdlang-codegen/testdata/dac/hvcc_quotes84.txt"),
    ("crates/pdlang-codegen/src/lower/threshold_env_tests.rs", re.compile(r"\bM\d{2}\b"),
     "the quotes M01-M32 of crates/pdlang-codegen/testdata/dac/hvcc_quotes84.txt"),
    ("crates/pdlang-codegen/src/lib.rs", re.compile(r"\bD(?:16|32)\b"), "FPU register counts"),
]


def skipped(path):
    for pat, _ in SKIP:
        if pat.endswith("/"):
            if path.startswith(pat):
                return True
        elif "/*" in pat:
            folder, ext = pat.split("/*", 1)
            if os.path.dirname(path) == folder and path.endswith(ext):
                return True
        elif path == pat:
            return True
    return False


class StaleSkip(Exception):
    """A FUNC_SKIP entry that no longer matches the tree."""


def func_spans(path, src):
    """(first, last) line of each module-level definition FUNC_SKIP lists for path, decorators included."""
    names = {n for p, ns, _ in FUNC_SKIP if p == path for n in ns}
    if not names:
        return []
    try:
        tree = ast.parse(src)
    except SyntaxError as e:
        raise StaleSkip(f"commentlint: {path}: FUNC_SKIP lists it but it does not parse: {e}") from e
    spans, found = [], set()
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and node.name in names:
            spans.append((min([d.lineno for d in node.decorator_list] + [node.lineno]), node.end_lineno))
            found.add(node.name)
    missing = sorted(names - found)
    if missing:
        raise StaleSkip(f"commentlint: {path}: FUNC_SKIP names not defined at module level: {', '.join(missing)}")
    return spans


def label_spans(path, text):
    return [m.span() for p, rx, _ in LABELS if path == p for m in rx.finditer(text)]


def c_comments(src, rust):
    """(line, text) of every comment in Rust (`rust`: nested block comments, raw strings) or C source."""
    out, i, n, line = [], 0, len(src), 1
    while i < n:
        c = src[i]
        if c == "\n":
            line += 1
            i += 1
        elif src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            out.append((line, src[i:j]))
            i = j
        elif src.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if rust and src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            for k, part in enumerate(src[i:j].split("\n")):
                out.append((line + k, part))
            line += src.count("\n", i, j)
            i = j
        elif rust and re.match(r'b?r#*"', src[i:i + 8]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            m = re.match(r'b?r(#*)"', src[i:])
            close = '"' + m.group(1)
            e = src.find(close, i + m.end())
            e = n if e < 0 else e + len(close)
            line += src.count("\n", i, e)
            i = e
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            line += src.count("\n", i, j + 1)
            i = j + 1
        elif c == "'":
            # a char literal ('x', '\n', '\''); otherwise a Rust lifetime, skipped as one character
            if i + 2 < n and src[i + 1] == "\\":
                j = src.find("'", i + 2 if src[i + 2] != "'" else i + 3)
                i = n if j < 0 else j + 1
            elif i + 2 < n and src[i + 2] == "'" and src[i + 1] != "\n":
                i += 3
            else:
                i += 1
        else:
            i += 1
    return out


def py_comments(src):
    """(line, text) of every `#` comment and docstring-position string in Python source."""
    out = []
    prev = tokenize.NEWLINE
    for t in tokenize.generate_tokens(io.StringIO(src).readline):
        if t.type == tokenize.COMMENT:
            out.append((t.start[0], t.string))
        elif t.type == tokenize.STRING and prev in (tokenize.NEWLINE, tokenize.INDENT, tokenize.DEDENT, tokenize.NL,
                                                    tokenize.ENCODING):
            for k, part in enumerate(t.string.split("\n")):
                out.append((t.start[0] + k, part))
        if t.type not in (tokenize.COMMENT, tokenize.NL):
            prev = t.type
    return out


def hash_comments(src):
    """(line, text) of the `#` part of each line, a `#` that starts a word outside quotes (shell, make)."""
    out = []
    for ln, line in enumerate(src.splitlines(), 1):
        q = None
        for k, ch in enumerate(line):
            if q:
                if ch == q and line[k - 1] != "\\":
                    q = None
            elif ch in "'\"":
                q = ch
            elif ch == "#" and (k == 0 or line[k - 1].isspace()):
                out.append((ln, line[k:]))
                break
    return out


def comments(path, src):
    if path.endswith(".rs"):
        return c_comments(src, True)
    if path.endswith((".c", ".h")):
        return c_comments(src, False)
    first = src.split("\n", 1)[0]
    if path.endswith(".py") or (first.startswith("#!") and "python" in first):
        try:
            return py_comments(src)
        except (tokenize.TokenError, IndentationError, SyntaxError):
            return hash_comments(src)
    if path.endswith(FORMATS_WITHOUT_COMMENTS):
        return []
    return hash_comments(src)


def findings(path, src):
    """(line, category, text) of every match in the comments of one file's source, outside FUNC_SKIP's spans."""
    out = []
    spans = func_spans(path, src)
    for ln, text in comments(path, src):
        if any(a <= ln <= b for a, b in spans):
            continue
        labels = label_spans(path, text)
        for name, rx in HARD:
            for m in rx.finditer(text):
                if name == "id" and any(a <= m.start() and m.end() <= b for a, b in labels):
                    continue
                out.append((ln, name, text.strip()[:160]))
    return out


def files_under(root, paths):
    for p in paths:
        full = os.path.join(root, p)
        if os.path.isfile(full):
            yield p
            continue
        for dp, dns, fns in os.walk(full):
            rel_dp = os.path.relpath(dp, root).replace(os.sep, "/")
            dns[:] = sorted(d for d in dns if d not in PRUNE and f"{rel_dp}/{d}" not in PRUNE_PATHS)
            for f in sorted(fns):
                yield os.path.relpath(os.path.join(dp, f), root).replace(os.sep, "/")


def run(root, paths, out=sys.stdout):
    """Lint PATHs under root; print the findings and the summary, return the number of findings.
    Raises StaleSkip when a FUNC_SKIP name is gone or a FUNC_SKIP file under a linted PATH is missing."""
    walked = [q.rstrip("/") for q in paths if os.path.exists(os.path.join(root, q))]
    for p in sorted({p for p, _, _ in FUNC_SKIP}):
        if any(p == q or p.startswith(q + "/") for q in walked) and not os.path.isfile(os.path.join(root, p)):
            raise StaleSkip(f"commentlint: {p}: FUNC_SKIP lists it but it is not under {root}")
    nf = ncl = hard = 0
    for rel in files_under(root, paths):
        if skipped(rel) or rel.endswith(FORMATS_WITHOUT_COMMENTS):
            continue
        try:
            with open(os.path.join(root, rel), encoding="utf-8") as fh:
                src = fh.read()
        except (UnicodeDecodeError, OSError):
            continue
        nf += 1
        ncl += len({ln for ln, text in comments(rel, src) if text.strip()})
        for ln, name, text in findings(rel, src):
            hard += 1
            print(f"{rel}:{ln}: {name}: {text}", file=out)
    print(f"commentlint: files={nf} comment-lines={ncl} hard={hard}", file=out)
    return hard


def main(argv):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    paths = []
    it = iter(argv)
    for a in it:
        if a == "--root":
            root = next(it, None)
            if root is None:
                print("commentlint: --root needs a directory", file=sys.stderr)
                return 2
        elif a.startswith("-"):
            print(__doc__, file=sys.stderr)
            return 2
        else:
            paths.append(a)
    for p in paths:
        if not os.path.exists(os.path.join(root, p)):
            print(f"commentlint: {p}: no such file or directory under {root}", file=sys.stderr)
            return 2
    try:
        hard = run(root, paths or [p for p in SCOPE if os.path.exists(os.path.join(root, p))])
    except StaleSkip as e:
        print(e, file=sys.stderr)
        return 2
    return 0 if hard == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
