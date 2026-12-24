#!/usr/bin/env python3
"""The layering guard (docs/ARCHITECTURE.md section 1.1, O1).

Checks the R1.4 / R2.1 invariant on the NON-TEST code of src/ and crates/pdlang-front/src/ (and, for the
front and control rules, on their test code too, below):

  front     the front end (crates/pdlang-front/src/: compat.rs, diag.rs, pdlex.rs, pdtree.rs + pdtree/,
            pdparse.rs, expr.rs + expr/) names no `lower`, no `inkwell` and no `crate::control`
  control   crates/pdlang-control/src/control.rs + crates/pdlang-control/src/control/ names no `lower`
            and no `inkwell`

Test code is exempt for the other rules: a file named `tests.rs` or `*_tests.rs`, a file whose first
item is `#![cfg(test)]`, and every item under a `#[cfg(test)]` attribute (an inline `mod ... { }` block,
a `mod x;` declaration, a test-only fn or use). The FRONT rules (`crate::control`, `crate::lower`, `lower`)
ALSO cover the front end's test code: the front end is its own crate (O23) and cannot name a control/lower
item even in a test, so the whole front-end file is scanned, test code included. The CONTROL rule covers
control's test code too: control's `lower`-dependent tests live in the root crate
(src/control_lowering_tests.rs), so the leaf control crate keeps no test that names `lower` or `inkwell`.
The control layer is the workspace crate `crates/pdlang-control`, so the control rule scans
crates/pdlang-control/src/control.rs +
crates/pdlang-control/src/control/. Comments, doc comments, string and char literals are not
uses: they are blanked (newlines kept, so line numbers hold) before the rules run.

KNOWN lists allowed `control -> lower` uses one by one; it is empty. An entry, if one is ever added,
allows only its own (file, full path), and goes stale (fails) when that use is not found.

Usage: python3 tests/tools/check_layers.py [--root DIR]   (DIR holds src/; default: this repo)
Prints what it checked and every violation as `<file>:<line>: <rule>: <text>`.
Exit 0 when there is no violation, 1 when there is one, 2 on a usage error.
"""

import os
import re
import sys

# rule name -> (file selector, [(pattern, what it forbids)])
FRONT_ROOTS = tuple(
    "crates/pdlang-front/src/" + r
    for r in ("compat.rs", "diag.rs", "ids.rs", "ids", "pdlex.rs", "pdtree.rs", "pdtree", "pdparse.rs", "expr.rs", "expr")
)
CONTROL_ROOTS = ("crates/pdlang-control/src/control.rs", "crates/pdlang-control/src/control")

# `lower` is also an ordinary word (`fn lower`, `.lower()`), so the guard matches the module only: a
# `crate::lower` / `super::lower` path or a bare `lower::` path.
LOWER_REF = re.compile(r"\b(?:crate|super)\s*::\s*lower\b|(?<![\w.:])lower\s*::")

RULES = [
    (
        "front",
        FRONT_ROOTS,
        [
            (LOWER_REF, "lower"),
            (re.compile(r"\binkwell\b"), "inkwell"),
            (re.compile(r"\bcrate\s*::\s*control\b"), "crate::control"),
        ],
    ),
    (
        "control",
        CONTROL_ROOTS,
        [
            (LOWER_REF, "lower"),
            (re.compile(r"\binkwell\b"), "inkwell"),
        ],
    ),
]

CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
CFG_TEST_INNER = re.compile(r"#\s*!\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
LOWER_PATH = re.compile(r"\bcrate\s*::\s*lower(?:\s*::\s*\w+)*")

# Allowed non-test uses, one `(rule, file, full path)` per entry: an unlisted use still fails, and an entry
# whose use is not found fails as "stale". Empty; a step that must allow one use lists it here.
KNOWN = set()


def is_test_file(path):
    base = os.path.basename(path)
    return base == "tests.rs" or base.endswith("_tests.rs")


def _blank(chars, a, b):
    """Replace chars[a:b] with spaces, keeping newlines."""
    for i in range(a, b):
        if chars[i] != "\n":
            chars[i] = " "


def strip_comments_and_literals(text):
    """Blank comments (line, nested block, doc), string / raw / byte strings and char literals.

    Lifetimes (`'ctx`) stay: a `'` starts a char literal only when a closing `'` follows one
    (possibly escaped) character.
    """
    chars = list(text)
    n = len(text)
    i = 0
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            j = n if j < 0 else j
            _blank(chars, i, j)
            i = j
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            j = i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            _blank(chars, i, j)
            i = j
            continue
        # raw strings r"..", r#".."#, br#".."#
        m = re.compile(r'b?r(#*)"').match(text, i)
        if m and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            close = '"' + m.group(1)
            j = text.find(close, m.end())
            j = n if j < 0 else j + len(close)
            _blank(chars, i, j)
            i = j
            continue
        if c == '"' or (c == "b" and i + 1 < n and text[i + 1] == '"'
                        and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_"))):
            j = i + (2 if c == "b" else 1)
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j = min(j + 1, n)
            _blank(chars, i, j)
            i = j
            continue
        if c == "'":
            m = re.compile(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'\n])'").match(text, i)
            if m:
                _blank(chars, i, m.end())
                i = m.end()
                continue
        i += 1
    return "".join(chars)


def _item_end(text, start):
    """End of the item that follows position `start` (an attribute's end): the matching `}` of
    its first top-level `{`, or its first top-level `;`."""
    depth = 0  # () and [] nesting
    i = start
    n = len(text)
    while i < n:
        c = text[i]
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif depth == 0 and c == ";":
            return i + 1
        elif depth == 0 and c == "{":
            braces = 0
            while i < n:
                if text[i] == "{":
                    braces += 1
                elif text[i] == "}":
                    braces -= 1
                    if braces == 0:
                        return i + 1
                i += 1
            return n
        i += 1
    return n


def strip_test_items(code):
    """Blank every item under `#[cfg(test)]` in already comment- and literal-free code."""
    chars = list(code)
    pos = 0
    while True:
        m = CFG_TEST.search(code, pos)
        if not m:
            break
        end = _item_end(code, m.end())
        _blank(chars, m.start(), end)
        pos = end
    return "".join(chars)


def non_test_code(text):
    """The file's non-test code, or None when the whole file is test code (`#![cfg(test)]`)."""
    code = strip_comments_and_literals(text)
    if CFG_TEST_INNER.search(code):
        return None
    return strip_test_items(code)


def rust_files(base, roots):
    out = []
    for r in roots:
        p = os.path.join(base, r)
        if os.path.isfile(p) and p.endswith(".rs"):
            out.append(p)
        elif os.path.isdir(p):
            for dp, dns, fns in os.walk(p):
                dns.sort()
                for f in sorted(fns):
                    if f.endswith(".rs"):
                        out.append(os.path.join(dp, f))
    return sorted(out)


def check(root, known=KNOWN):
    """Return (violations, summary, allowed): violations as (relpath, line, rule, what, line text);
    `allowed` the (relpath, line, path) uses `known` allows. A `known` entry with no use left is a
    violation of its own (what = "stale")."""
    violations = []
    summary = []
    allowed = []
    seen = set()
    for rule, roots, pats in RULES:
        files = rust_files(root, roots)
        checked = 0
        exempt = 0
        # The front-end `crate::control` / `crate::lower` / `lower` rules also cover its TEST code:
        # the front end is its own crate and cannot name those items even in a test, so a regression
        # must fail here. The control rule covers its test code too: the leaf control crate cannot
        # see `lower` or
        # `inkwell` in a test either.
        covers_tests = rule in ("front", "control")
        for path in files:
            rel = os.path.relpath(path, root).replace(os.sep, "/")
            with open(path, encoding="utf-8") as f:
                text = f.read()
            if covers_tests:
                # Scan the whole file (comments and literals still blanked), test code included.
                code = strip_comments_and_literals(text)
            else:
                if is_test_file(path):
                    exempt += 1
                    continue
                code = non_test_code(text)
                if code is None:
                    exempt += 1
                    continue
            checked += 1
            raw_lines = text.split("\n")
            for ln, line in enumerate(code.split("\n"), 1):
                for pat, what in pats:
                    if not pat.search(line):
                        continue
                    if what == "lower":
                        paths = [re.sub(r"\s+", "", p) for p in LOWER_PATH.findall(line)]
                        bare = len(pat.findall(line)) != len(paths)
                        ok = [p for p in paths if (rule, rel, p) in known]
                        for p in ok:
                            seen.add((rule, rel, p))
                        if paths and not bare and len(ok) == len(paths):
                            for p in paths:
                                allowed.append((rel, ln, p))
                            continue
                    violations.append((rel, ln, rule, what, raw_lines[ln - 1].strip()))
        summary.append((rule, roots, [w for _, w in pats], checked, exempt))
    for rule, rel, p in sorted(set(known) - seen):
        violations.append((rel, 0, rule, "stale", "allowed use %s no longer found: drop it from KNOWN" % p))
    return violations, summary, allowed


def main(argv, known=KNOWN):
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    args = list(argv)
    if args[:1] == ["--root"] and len(args) == 2:
        root = args[1]
    elif args:
        print("usage: python3 tests/tools/check_layers.py [--root DIR]", file=sys.stderr)
        return 2
    if not os.path.isdir(os.path.join(root, "src")):
        print("check_layers: no src/ under %s" % root, file=sys.stderr)
        return 2
    violations, summary, allowed = check(root, known)
    for rule, roots, whats, checked, exempt in summary:
        print("check_layers rule=%s files=%s non-test files checked=%d test files exempt=%d forbids=%s"
              % (rule, ",".join(roots), checked, exempt, ",".join(whats)))
    for rel, ln, p in allowed:
        print("known %s:%d: %s (KNOWN)" % (rel, ln, p))
    for rel, ln, rule, what, line in violations:
        if what == "stale":
            print("%s: %s: stale: %s" % (rel, rule, line))
        else:
            print("%s:%d: %s: uses %s: %s" % (rel, ln, rule, what, line))
    print("check_layers: %s (%d violation%s, %d known use%s allowed)"
          % ("FAIL" if violations else "ok", len(violations), "" if len(violations) == 1 else "s",
             len(allowed), "" if len(allowed) == 1 else "s"))
    return 1 if violations else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
