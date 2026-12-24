#!/usr/bin/env python3
"""Self-test of tests/tools/check_layers.py (docs/ARCHITECTURE.md O1).

Builds a small src/ tree in a temporary directory (under $SCRATCH_DIR when set, never in the
worktree), checks that the clean tree passes, then plants one bad use per rule in a copy and checks
that it fails with that rule; also checks that the KNOWN allowance allows only its own (file, path)
and goes stale.

Test-code coverage differs by rule (the front end and control are crates of their own, O23):
  - front and control: comment / doc-comment / string uses still pass, but `crate::control` (front) /
    `crate::lower` / `lower` / `inkwell` in TEST code (a `#[cfg(test)] mod { }` block, a `#[cfg(test)]` fn,
    a `*_tests.rs` / `tests.rs` file) FAIL: once the front end or control is its own crate it must name no
    control/lower item even in a test. Covered by the front and control test-code plants below.
Exit 0 when every case holds, 1 otherwise.
"""

import contextlib
import io
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_layers  # noqa: E402

# A small tree shaped like src/: front-end files, control files, a lower that may use anything.
TREE = {
    "src/lib.rs": "pub mod pdlex;\npub mod pdtree;\npub mod pdparse;\npub mod expr;\npub mod control;\npub mod lower;\n",
    "crates/pdlang-front/src/compat.rs": "pub enum CompatMode { Hvcc }\n",
    "crates/pdlang-front/src/diag.rs": "pub struct Diag { text: String }\n",
    "crates/pdlang-front/src/pdlex.rs": "pub fn lex(s: &str) -> usize { s.len() }\n",
    "crates/pdlang-front/src/pdparse.rs": (
        "//! The parser; lower and crate::control read its tree (a doc comment is not a use).\n"
        "use crate::pdlex;\n"
        "/// `crate::lower::x` in a doc comment.\n"
        "pub fn parse<'a>(s: &'a str) -> usize { let _m = \"lower::nope inkwell\"; let _c = 'x'; pdlex::lex(s) }\n"
        "/* block comment: inkwell /* nested crate::control */ still a comment */\n"
        "pub fn raw() -> &'static str { r#\"crate::lower \"inkwell\"\"# }\n"
    ),
    "crates/pdlang-front/src/pdtree.rs": (
        "use crate::pdparse;\n"
        "pub fn tree(s: &str) -> usize { pdparse::parse(s) }\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    // a comment naming crate::control and crate::lower is still blanked, even in a front test\n"
        "    #[test]\n"
        "    fn parses() { let _ = super::tree(\"crate::lower inkwell\"); }\n"
        "}\n"
        "#[cfg(test)]\n"
        "fn helper() -> usize { crate::pdparse::parse(\"\") }\n"
        "#[cfg(test)]\n"
        "mod more_tests;\n"
    ),
    "crates/pdlang-front/src/pdtree/abs_tests.rs": "use crate::pdparse;\n#[test]\nfn t() { let _ = pdparse::parse(\"\"); }\n",
    "crates/pdlang-front/src/expr.rs": "pub mod cfold;\n#[cfg(test)]\nmod tests;\npub fn e() {}\n",
    "crates/pdlang-front/src/expr/cfold.rs": "pub fn fold() -> f64 { 1.0 }\n",
    "crates/pdlang-front/src/expr/tests.rs": "// front test code: crate::control / crate::lower here would now fail; none is named.\nuse crate::expr;\n",
    "crates/pdlang-control/src/control.rs": "mod plan;\npub use plan::*;\nuse crate::pdparse;\n#[cfg(test)]\nmod ink_tests;\n",
    "crates/pdlang-control/src/control/plan.rs": "pub fn plan() -> usize { crate::pdparse::parse(\"\") }\n",
    "crates/pdlang-control/src/control/ink_tests.rs": "use crate::pdparse;\n#[test]\nfn t() { let _ = pdparse::parse(\"\"); }\n",
    "src/lower.rs": "use inkwell::context::Context;\nuse crate::control;\npub fn lower() {}\n",
}

# rule -> (file, line appended, the `what` the guard must report)
PLANTS = [
    ("front", "crates/pdlang-front/src/compat.rs", "use crate::control::plan;", "crate::control"),
    ("front", "crates/pdlang-front/src/pdlex.rs", "use crate::lower::lower;", "lower"),
    ("front", "crates/pdlang-front/src/diag.rs", "use crate::control::plan;", "crate::control"),
    ("front", "crates/pdlang-front/src/pdparse.rs", "fn f() { let _ = lower::lower(); }", "lower"),
    ("front", "crates/pdlang-front/src/pdtree.rs", "use inkwell::context::Context;", "inkwell"),
    ("front", "crates/pdlang-front/src/expr/cfold.rs", "use crate::control::plan;", "crate::control"),
    ("front", "crates/pdlang-front/src/expr.rs", "pub fn g() -> usize { crate :: control :: plan() }", "crate::control"),
    ("control", "crates/pdlang-control/src/control/plan.rs", "use crate::lower::lower;", "lower"),
    ("control", "crates/pdlang-control/src/control.rs", "use inkwell::module::Module;", "inkwell"),
    # a test-module use followed by a NON-test use: the test block must end at its brace
    ("front", "crates/pdlang-front/src/pdtree.rs", "#[cfg(test)]\nmod t2 { fn x() {} }\nuse crate::lower;", "lower"),
    # front-end TEST code is covered — crate::control in a `#[cfg(test)]` fn fails,
    ("front", "crates/pdlang-front/src/pdtree.rs", "#[cfg(test)]\nfn probe() { let _ = crate::control::plan(); }", "crate::control"),
    # and crate::lower in a front-end `*_tests.rs` file fails too.
    ("front", "crates/pdlang-front/src/pdtree/abs_tests.rs", "fn p() { let _ = crate::lower::lower(); }", "lower"),
    # control TEST code is covered too — crate::lower in a `#[cfg(test)]` fn fails,
    ("control", "crates/pdlang-control/src/control/plan.rs", "#[cfg(test)]\nfn probe() { let _ = crate::lower::lower(); }", "lower"),
    # inkwell in a `#[cfg(test)] mod { }` block fails,
    ("control", "crates/pdlang-control/src/control/plan.rs", "#[cfg(test)]\nmod t3 { use inkwell::context::Context; }", "inkwell"),
    # and crate::lower in a control `*_tests.rs` file fails.
    ("control", "crates/pdlang-control/src/control/ink_tests.rs", "fn p() { let _ = crate::lower::lower(); }", "lower"),
]

FAILS = []


def expect(cond, msg):
    print(("ok   " if cond else "FAIL ") + msg)
    if not cond:
        FAILS.append(msg)


def write_tree(root, extra=None):
    files = dict(TREE)
    for rel, text in (extra or {}).items():
        files[rel] = files.get(rel, "") + text
    for rel, text in files.items():
        p = os.path.join(root, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(text)


def main():
    base = os.environ.get("SCRATCH_DIR") or None
    tmp = tempfile.mkdtemp(prefix="check_layers_", dir=base)
    try:
        clean = os.path.join(tmp, "clean")
        write_tree(clean)
        v, summary, _ = check_layers.check(clean, known=set())
        expect(v == [], "clean tree (test modules, test fns, *_tests.rs, tests.rs, comments, strings) passes: %r" % v)
        counts = {s[0]: (s[3], s[4]) for s in summary}
        expect(counts.get("front") == (9, 0), "front rule checks every front file incl. test code (none exempt): %r"
               % (counts.get("front"),))
        expect(counts.get("control") == (3, 0), "control rule checks every control file incl. test code (none exempt): %r"
               % (counts.get("control"),))

        for i, (rule, rel, line, what) in enumerate(PLANTS):
            root = os.path.join(tmp, "plant%d" % i)
            write_tree(root, {rel: line + "\n"})
            v, _, _ = check_layers.check(root, known=set())
            hit = [x for x in v if x[0] == rel and x[2] == rule and x[3] == what]
            expect(len(v) == 1 and len(hit) == 1, "planted %s in %s fails rule %s: %r" % (what, rel, rule, v))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = check_layers.main(["--root", root], known=set())
            expect(rc == 1 and ("%s:" % rel) in out.getvalue() and "check_layers: FAIL" in out.getvalue(),
                   "the CLI exits 1 and names %s on the planted %s (rc %d)" % (rel, what, rc))

        # KNOWN: an allowed (rule, file, path) passes; the same path from another file fails; a stale entry fails.
        root = os.path.join(tmp, "known")
        write_tree(root, {"crates/pdlang-control/src/control/plan.rs": "fn k() { crate::lower::lower(); }\n"})
        allow = {("control", "crates/pdlang-control/src/control/plan.rs", "crate::lower::lower")}
        v, _, allowed = check_layers.check(root, known=allow)
        expect(v == [] and len(allowed) == 1, "a KNOWN use passes and is listed: %r %r" % (v, allowed))
        write_tree(root, {"crates/pdlang-control/src/control/plan.rs": "fn k() { crate::lower::lower(); }\n",
                          "crates/pdlang-control/src/control.rs": "fn k2() { crate::lower::lower(); }\n"})
        v, _, _ = check_layers.check(root, known=allow)
        expect([x[0] for x in v] == ["crates/pdlang-control/src/control.rs"], "the same path from a file KNOWN does not name fails: %r" % v)
        v, _, _ = check_layers.check(clean, known=allow)
        expect(len(v) == 1 and v[0][3] == "stale", "a KNOWN entry with no use left fails as stale: %r" % v)
        root = os.path.join(tmp, "known2")
        write_tree(root, {"crates/pdlang-control/src/control/plan.rs": "fn k() { crate::lower::lower(); crate::lower::other(); }\n"})
        v, _, _ = check_layers.check(root, known=allow)
        expect(len(v) == 1 and v[0][3] == "lower", "a line with a KNOWN and a new path fails: %r" % v)

        expect(check_layers.main(["--bogus"]) == 2, "a bad argument exits 2")
    finally:
        shutil.rmtree(tmp)
    print("test_check_layers: %s (%d failure%s)" % ("FAIL" if FAILS else "ok", len(FAILS), "" if len(FAILS) == 1 else "s"))
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
