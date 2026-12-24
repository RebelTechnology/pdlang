#!/usr/bin/env bash
# tests/tools/irdiff_mode.sh: is a branch pdlang's IR in one compatibility mode identical to a base
# pdlang's? With a row selector.
#
#   tests/tools/irdiff_mode.sh <mode> <master pdlang> <branch pdlang> [out] [--sel REGEX | --all] [--base-tree DIR [--allow-lift]]
#                          [--keep-names] [--drop-warning NAME]... [--drop-mode-help] [--base-arg ARG]... [--branch-arg ARG]...
#   tests/tools/irdiff_mode.sh --modes <A>,<B> <pdlang> [out] [--sel REGEX | --all] [--keep-names] [--drop-warning NAME]...
#                          [--drop-mode-help] [--base-arg ARG]... [--branch-arg ARG]...
#   tests/tools/irdiff_mode.sh --tag [--sel REGEX | --all] PATCH...      (only the tags below, no pdlang, any host)
#
# Run INSIDE the build image (ci/container.sh run bash tests/tools/irdiff_mode.sh ...), from the worktree root.
#
# The two-mode form (--modes) runs ONE pdlang with mode spec A as "base" and B as "new" over the same rows and
# kinds: is mode A's IR exactly mode B's? A mode spec is a mode name with optional `+flag` suffixes, each passed
# after `-fcompat=<mode>` as spec_flags() writes it: `hvcc+fast-math` is `-fcompat=hvcc -ffast-math`, and the
# inexact flags keep their own name, `pdlang+fmath=host` is `-fcompat=pdlang -fmath=host` (so is
# `pdlang+math=host`; `--spec-flags SPEC...` prints them). The flags go to the driver kinds (drv, arm) only: the render-emit-* commands take no `-f` flag but -fcompat=, so when either spec has a flag
# the render kinds (mul, muls, ctx, ctxr) are skipped, and the summary line ends `skipped=<n>` (the comparisons not
# made). Its default out is $SCRATCH_DIR/irdiff_<A>_vs_<B>; everything else below holds for it, with `mode=<m>` in
# the summary line read as `modes=<A>,<B>`.
#
# Rows: every row of tests/corpus/corpus.txt and every committed probe under
# tests/corpus/*/probes/ or a crate's crates/*/testdata/*/probes/ (a flat `probes/*.pd` or plibpd's
# one-folder-per-row `probes/<row>/*.pd`) that holds a selected object; plus every `*.pd` directly in a folder that
# tests/tools/irdiff-sets.txt lists (a flat set outside every `probes/` folder) that holds a selected object, compared as
# a probe row (every kind), except an abstraction another `.pd` of the folder uses (an `#X obj` line naming its stem); plus FascinationMachine I-V and every row of tests/corpus/corpus.txt (always, as the evidence
# script); plus the compliance test suite's rows (below). A listed folder that does not exist is an error (exit 2). A row's key is its path with `/` -> `_`, unique per path. A
# selected object is an `#X obj` line whose object name matches
#   default   r|receive|metro|del|delay|pipe|line   (the queue objects, the evidence script's selector)
#   --sel R   R, an extended regex for the object name, e.g. 'cpole~|rpole~' (anchored: the whole name must match,
#             after an optional library prefix: `--sel popmenu` selects `else/popmenu` too; so does the default);
#             an R matching `floatatom`, `symbolatom` or `listbox` whole also selects that box's own record
#             (`#X floatatom ...`: Pd saves the atom boxes so, not as `#X obj` lines)
#   --all     any line: every row of every corpus and every probe
# Kinds per row: driver -S -emit-llvm, render-emit-mul, render-emit-mul with noise seeds (rows with noise~),
# render-emit-ctx, render-emit-ctx with the row's `.hvseed.txt` seeds (when it has one), driver thumbv7em. The driver
# kinds' (drv, arm) IR is the mid-end pipeline's output, written before code generation; the render kinds' `.ll` is
# written after their object, so it also holds what the code generator's own IR passes changed.
# Every emit gets -fcompat=<mode>. The driver kinds (drv, arm) build with the public driver's host-receive rule; the
# render kinds pass `--host-receive-all`, so a probe whose idle `[r pin]` keeps it on the run-time queue is still
# compared there (with the public rule its IR is the driver kind's, or both refuse), except on a row whose folder holds
# `<stem>.default-receive` (the marker tests/tools/plibpd.py honours): its render kinds build under the default rule on
# both sides, as its gate builds it.
# Suite rows: each patch a row of tests/cases/*.mk names (`<patch>-<mode>`; tests/tools/irrows.py lists them), once,
# as `tests/patches/<family>/<patch>.pd`, when its rows run in the mode compared (the two-mode form: in both modes)
# and the file it builds holds a selected object; an abstraction no row names is no row. A suite row is compared on
# the driver kinds only (drv, arm: tools/render.sh builds it with the public driver; the render kinds are not the
# suite's build), unless it is also a row listed above (a tests/corpus/corpus.txt row under tests/patches/): that one keeps
# every kind, its render kinds built from the committed patch as any row's. A suite row's driver kinds build it, each
# side with the flags tools/render.sh passes in that side's mode: --host-receive-all for a patch with a `.events` file or a
# `RECEIVE_ALL` argument (tests/tools/cases.py), and in hvcc mode for a patch with an hvcc golden; `--ext-path=<root>/<folder>` for one with
# an `EXT_PATH` argument. A sigexpr or soundfiler row builds from the copy the suite renders, `<out>/suite/tap/<patch>.pd`
# or `<out>/suite/sf/<patch>.pd` (made by tests/rules.mk, with the abstractions or sound files beside it): its
# selected object, tag and driver kinds' IR are the copy's, its path, key and --base-tree label the committed patch's. One more line
# follows the summary (and base-tree) line:
#   suite: rows=<k> comparisons=<c> differing=<d>
# k suite rows listed (included in rows=N), c and d their comparisons and differing ones (included in the summary's).
# Listing the suite rows and making the copies run under an exclusive lock, $SCRATCH_DIR/.irdiff_suite.lock (flock),
# so runs started together in one scratch dir and worktree take that step one after another (each takes seconds);
# when the copies fail, the make's exit code and the last lines of <out>/suite.make.log are printed with the error.
# Equal = same IR text, same exit code, same stderr (the .base/.new file names masked).
# IR text that differs byte-wise but is the same after ll_names (each function's local value names renumbered in order
# of first appearance: LLVM's pass pipeline names its new values differently from run to run of one binary) is the
# same IR text, counted in I and in M. A comparison whose stderr differs only in the class lists of a `... is driven
# by `<class>`, expected <list> (<list> scope)` lowering message is equal too (the lists grow whenever a change lowers
# a new class), counted in I and in L; every other stderr change differs. tests/tools/test_irdiff_mode.sh checks these cases.
# Prints one `DIFF <kind> <row> (rc a vs b) tag=<tag>` line per differing comparison, then
#   mode=<m> sel=<selector> rows=N (with a selected object: S) comparisons=C identical=I same-errlist=L same-names=M differing=D stderr-only=E
# (E of the D differing comparisons have the same IR text, as I counts it, and the same exit code: only their stderr
# differs, whatever their tag) and the exit-0 count per kind, then the differing rows grouped by tag, one
#   <tag> <row> <kind>,<kind>...
# line per row (tag order own, abs, none), and a `tag <tag>: N rows` count per tag. A row's tag:
#   own   the row's own file holds a selected object (subpatches included: they are in the file)
#   abs   only an abstraction it uses does: a `<name>.pd` for an `#X obj` name, looked up the way Pd looks it up
#         (the using file's directory, then its `#X declare -path` dirs, then the row's), recursively
#   none  neither
# --base-tree DIR (the one-mode form only; the --modes form refuses it) tells which rows the branch ADDED: DIR is a
# worktree of the base commit, laid out like this one. A row with a relative path that does not exist under DIR is
# NEW (an absolute path, as the FascinationMachine rows have, never is). A new row is listed whatever --sel or the
# default selection (a corpus*.txt, probe or suite row holding no selected object included: a task's new row is
# never left out of its run), and compared in full, both binaries run on it; only its label and count change:
#   - every DIFF line of a new row ends `tag=new` (new takes precedence over own, abs and none), and the by-tag list
#     starts with the `new` rows and a `tag new: N rows` count;
#   - one more line follows the summary line:
#       base-tree DIR: new-rows=<n> differing-new=<k> differing-outside-new=<m>
#     n rows listed and new, k differing comparisons of new rows, m the other differing comparisons;
#   - the exit code is 0 when m=0 (a branch that only changes how its own new rows compile passes), 1 otherwise.
# A task that adds probes states its result as `differing-outside-new=0`. Without the option nothing above changes.
# --allow-lift (only with --base-tree, one-mode form, any mode but hvcc: a lift would move hvcc-mode output; each other
# use is a usage error, exit 2) tells which comparisons are a LIFT: a differing comparison, on a row the base tree has,
# whose base binary refused the row (exit code non-zero) and whose branch binary compiled it (exit code 0). A task that
# lowers a form the base refuses gets those and no other; a lift is expected from such a task only. A lifted comparison
# is not a regression, but it is a changed output, so its rows are to be READ (the branch's IR against the form's
# meaning), never skipped. A new row keeps `tag=new` whatever its codes. With the flag:
#   - the DIFF line of a lifted comparison ends `tag=lifted`; the by-tag list gets the `lifted` rows (after the `new`
#     rows) and a `tag lifted: N rows` count (N rows with a lifted comparison; a row's other differing kinds stay
#     listed under its own tag);
#   - a MOVED refusal: a differing comparison, on a row the base tree has, refused on both sides with the same non-zero
#     exit code and the same IR, whose stderr differs (lowering the first refused box makes the compiler stop at the
#     next refused one, so the refusal text moves on). Its DIFF line ends `tag=moved` and is followed by two lines,
#     `  base: <line>` and `  new:  <line>`, each side's first `error:` line (`(no error: line)` when it has none),
#     to be read; the by-tag list gets the `moved` rows (after the `lifted` rows) and a `tag moved: N rows` count.
#     A comparison whose exit code differs (15 vs 1) is not moved;
#   - the base-tree line becomes
#       base-tree DIR: new-rows=<n> differing-new=<k> lifted=<l> moved=<j> differing-outside-new=<m>
#     l lifted comparisons, j moved ones, m the differing comparisons that are neither new, lifted nor moved: a row the
#     base compiled and the branch refuses stays in m;
#   - the exit code is 0 when m=0.
# Without the flag a lifted or moved comparison is an ordinary differing one (a changed refusal text is a changed
# diagnostic and shows as a DIFF) and nothing above changes.
# --keep-names (either form) also writes, per row, each side's driver-kind IR unoptimised and with the lowering's own
# local value names (`-S -emit-llvm -O0`, with the drv kind's mode, flags and source file) to
#   <out>/names/<key>.base.ll and <out>/names/<key>.new.ll   (with .err and .rc beside them)
# for a census of IR shapes (the compared kinds' IR is the optimised one, its names renumbered by the passes). These
# emits are compared with nothing: every count above stays as without the option; one more line follows the suite line:
#   keep-names <out>/names: rows=<n> base-exit0=<a> new-exit0=<b>
# --drop-warning NAME (repeatable; NAME as docs/CLI.md "Warnings" names it, e.g. dollar-zero-value) removes from both
# sides' stderr, before every stderr compare above, each diagnostic block of that warning: a line holding `warning:`,
# then its source line (`#...`), caret line and `note:` lines, whose text holds `[-W<NAME>]` (the driver kinds print
# the name at the end of the warning line). The render kinds' `pdlang: warning: ...` lines carry no name, so they are never
# dropped. The driver's closing count lines lose the dropped warnings too: `<w> warning(s)[ and <e> error(s)]
# generated.` counts w less the dropped names' counts, read from the `note: <k> -W<name>, ...` line under it, which
# loses those names' entries (the line goes when no entry is left, the `generated.` line when no warning or error is
# left), worded as the driver words it (`1 warning`, `2 warnings`). A comparison equal only once the blocks are dropped
# is identical (counted in I); one more line follows the suite (and keep-names) line:
#   drop-warning <NAME>[,<NAME>...]: identical-once-dropped=<k>
# k of the I identical comparisons whose stderr differed before the drop.
# --drop-mode-help (either form, any mode) removes from both sides' stderr, before every stderr compare above, each
# `<file>: help: this patch builds with -fcompat=<mode>[ or -fcompat=<mode>]` line: the help the driver adds under a
# refusal when another mode builds the patch, which appears or goes whenever a change lifts or adds a refusal in that
# other mode, the refused mode's own output unchanged. The render kinds print no such line. Every other stderr line
# (the refusal itself included) is compared as without it. One more line follows the suite (keep-names, drop-warning)
# line:
#   drop-mode-help: identical-once-dropped=<k>
# k of the I identical comparisons whose stderr differed with those lines kept (with --drop-warning, after its drop).
# --base-arg ARG / --branch-arg ARG (either form, repeatable) pass ARG, one word as given, to only the base's / the
# branch's driver kinds (drv, arm, and --keep-names' emits), after the mode's flags: a flag only one binary has, or one
# side's build of another choice. The render kinds take no driver flag, so with either option they are skipped as for a
# flagged mode spec, and the one-mode summary line gets `skipped=<n>` before `stderr-only=` too; one more line follows
# the suite line:
#   side-args: base <args|(none)>; branch <args|(none)>
# Exit 0 when D=0 (with --base-tree: m=0), 1 when some comparison differs (m>0), 2 on a usage error (a DIR that is
# not a directory included), outside the image or when a pdlang binary does not run (outside the image every row
# would "differ": a misleading result, not a check).
# --tag prints `<tag> <patch>` per PATCH and exits 0 (2 on a usage error or a missing PATCH); it needs no image.
set -u
usage () {
  echo "usage: tests/tools/irdiff_mode.sh <mode> <master pdlang> <branch pdlang> [out] [--sel REGEX | --all] [--base-tree DIR [--allow-lift]]" >&2
  echo "       (--base-tree DIR: a worktree of the base commit; a row missing there is new, tag=new, compared whatever the selection, and only the other differences fail)" >&2
  echo "       (--allow-lift, with --base-tree, not hvcc mode: a row the base refuses and the branch compiles is tag=lifted, and one both refuse with the same code but another text tag=moved; neither a failure; read those rows)" >&2
  echo "       tests/tools/irdiff_mode.sh --modes <A>,<B> <pdlang> [out] [--sel REGEX | --all]   (A, B: mode[+flag...])" >&2
  echo "       (either form: --keep-names writes each side's -O0 driver IR with value names to <out>/names/; --drop-warning NAME," >&2
  echo "        repeatable, drops that named warning's diagnostic blocks and its share of the closing count lines from both sides'" >&2
  echo "        stderr before the compare; --drop-mode-help drops the \`help: this patch builds with -fcompat=...\` lines;" >&2
  echo "        --base-arg ARG / --branch-arg ARG, repeatable, pass ARG to that side's driver kinds only, the render kinds skipped)" >&2
  echo "       tests/tools/irdiff_mode.sh --tag [--sel REGEX | --all] PATCH..." >&2
  echo "       tests/tools/irdiff_mode.sh --spec-flags SPEC...   (each spec's driver flags)" >&2
  exit 2
}
# spec_flags SPEC: the driver flags of SPEC's `+flag` suffixes, space-separated (empty when it has none): the
# inexact flags (docs/DESIGN-inexact.md section 1) are written as their option without the dash, `fmath=host` is
# `-fmath=host` and `fprecision=single` is `-fprecision=single`, their leading `f` optional (`precision=single` is
# `-fprecision=single` too); any other flag is `-f<flag>` (`fast-math` is `-ffast-math`). tests/tools/inexact/leg.py's
# driver_args() reads a spec the same way (tests/tools/test_irdiff_mode.sh checks both on the same specs).
spec_flags () {
  local rest="$1" f out=""
  case "$rest" in *+*) rest="${rest#*+}" ;; *) return 0 ;; esac
  while :; do
    f="${rest%%+*}"
    case "$f" in
      fmath=*|fprecision=*) out="${out:+$out }-$f" ;;
      *) out="${out:+$out }-f$f" ;;
    esac
    [ "$f" = "$rest" ] && break
    rest="${rest#*+}"
  done
  echo "$out"
}
# spec_ok SPEC: a mode name, then zero or more `+flag` suffixes, none empty, of letters, digits, `-` and `=`.
spec_ok () { echo "$1" | grep -qE '^[a-z]+(\+[A-Za-z0-9=-]+)*$'; }
# err_of FILE: an emit's stderr with the .base/.new output file names masked and, with --drop-warning, the dropped
# warnings' blocks and counts removed (dropw), with --drop-mode-help the other-mode help lines (droph).
masked () { sed 's/\.\(base\|new\)\././g' "$1"; }
err_of () {
  if [ -n "$dropw" ] && [ "$droph" = 1 ]; then masked "$1" | dropw | droph
  elif [ -n "$dropw" ]; then masked "$1" | dropw
  elif [ "$droph" = 1 ]; then masked "$1" | droph
  else masked "$1"
  fi
}
# droph: stdin without the driver's `<file>[:<line>:<col>]: help: this patch builds with -fcompat=...` lines.
droph () { sed -E '/(^|: )help: this patch builds with -fcompat=/d'; }
# dropw: stdin without the diagnostic blocks of the --drop-warning names ($dropw, space-separated). A block is a line
# that is no note, source or caret line, then the `: note: ` lines, source lines (a record, `#...`) and caret lines
# (`^` and `~` after blanks) that follow it; it is dropped when its first line holds `warning:` and some line of it
# holds `[-W<name>]` for a listed name. The closing `... generated.` line is held back until the next line: when that
# is the `note: <k> -W<name>, ...` count line, the listed names' entries leave it and their counts leave the warning
# count (recount), so the two lines read as the driver would print them without those warnings.
dropw () {
  awk -v names="$dropw" '
    BEGIN { n = split(names, nm, " "); for (i = 1; i <= n; i++) dn[nm[i]] = 1 }
    function plural(k, word) { return k " " word (k == 1 ? "" : "s") }
    # recount(f): print the held `generated.` line and the count line f without the listed names.
    function recount(f,   s, m, ent, kv, j, kept, dropped, a, w, e, head) {
      s = substr(f, 7); m = split(s, ent, ", "); kept = ""; dropped = 0
      for (j = 1; j <= m; j++) {
        split(ent[j], kv, " ")
        if (substr(kv[2], 3) in dn) dropped += kv[1]
        else kept = kept (kept == "" ? "" : ", ") ent[j]
      }
      split(heldf, a, " "); w = 0; e = 0
      if (a[2] ~ /^warnings?$/) { w = a[1]; if (a[3] == "and") e = a[4] } else e = a[1]
      w -= dropped; head = ""
      if (w > 0) head = plural(w, "warning")
      if (e > 0) head = head (head == "" ? "" : " and ") plural(e, "error")
      if (head != "") print head " generated."
      if (kept != "") print "note: " kept
    }
    # emit(b, f): a kept block b whose first line is f.
    function emit(b, f) {
      if (held != "") {
        if (f ~ /^note: [0-9]+ -W/) { recount(f); held = ""; printf "%s", substr(b, length(f) + 2); return }
        printf "%s", held; held = ""
      }
      if (f ~ /^[0-9]+ (warnings?|errors?)( and [0-9]+ errors?)? generated\.$/) { held = b; heldf = f; return }
      printf "%s", b
    }
    function flush(   i, drop) {
      drop = 0
      if (blk != "" && first ~ /warning:/) for (i = 1; i <= n; i++) if (index(blk, "[-W" nm[i] "]")) drop = 1
      if (!drop && blk != "") emit(blk, first)
      blk = ""
    }
    !(/: note: / || /^#/ || /^[ \t]*\^[~^ \t]*$/) { flush(); first = $0 }
    { blk = blk $0 "\n" }
    END { flush(); if (held != "") printf "%s", held }'
}
# ll_names FILE: FILE's IR text with each function's local value names renamed `%v1`, `%v2`, ... in order of first
# appearance in the body (a block label `name:` is the local `%name`), the numbering starting again in each `define`.
# A function's arguments (the `%` names of its `define` line) and the module's named types (`%T = type ...`) keep
# their names, and nothing outside a function body changes. LLVM's pass pipeline numbers its new values (`%bc107`)
# differently from one run to the next of the same binary, so two emits equal under this renaming are the same IR;
# any other change (an instruction, its order, an operand, a constant, a type, a global or function name, an
# attribute, metadata) still differs.
ll_names () {
  awk '
    function ren(tok) {
      if (tok in types || tok in keep) return tok
      if (!(tok in map)) map[tok] = "%v" (++nv)
      return map[tok]
    }
    function rename(s,   out) {
      out = ""
      while (match(s, /%("[^"]*"|[-a-zA-Z$._0-9]+)/)) {
        out = out substr(s, 1, RSTART - 1) ren(substr(s, RSTART, RLENGTH))
        s = substr(s, RSTART + RLENGTH)
      }
      return out s
    }
    !body && /^%("[^"]*"|[-a-zA-Z$._0-9]+) = type / { types[$1] = 1; print; next }
    !body && /^define / {
      body = 1; nv = 0; split("", map); split("", keep); s = $0
      while (match(s, /%("[^"]*"|[-a-zA-Z$._0-9]+)/)) { keep[substr(s, RSTART, RLENGTH)] = 1; s = substr(s, RSTART + RLENGTH) }
      print; next
    }
    body && /^}/ { body = 0; print; next }
    body && match($0, /^("[^"]*"|[-a-zA-Z$._0-9]+):/) {
      print substr(ren("%" substr($0, 1, RLENGTH - 1)), 2) ":" rename(substr($0, RLENGTH + 1)); next
    }
    body { print rename($0); next }
    { print }
  ' "$1"
}
# errlist: stdin with the class lists of a `... is driven by `<class>`, expected <list> (<list> scope)` lowering
# message masked: the lists name every class the walk lowers, so they grow with each newly lowered class.
errlist () { sed 's/\(is driven by `[^`]*`, expected \)[^ ]*\( ([^ )]* scope)\)\{0,1\}/\1<classes>/g'; }
# selre: $sel, the selected-object line pattern: the name after an optional library prefix (`else/popmenu`
# matches `popmenu`) must match $names whole. Pd saves its atom boxes as records of their own (`#X floatatom`,
# `#X symbolatom`, `#X listbox`, not `#X obj`): each of the three names $names matches whole selects its records too.
selre () {
  local c atoms=""
  if [ $all = 1 ]; then sel='.'; return; fi
  sel="^#X obj [-0-9.]+ [-0-9.]+ ([^ ;/]+/)?($names)( |;)"
  for c in floatatom symbolatom listbox; do
    printf '%s\n' "$c" | grep -Eqx "($names)" && atoms="${atoms:+$atoms|}$c"
  done
  [ -z "$atoms" ] || sel="$sel|^#X ($atoms) "
}
# decl_dirs FILE: FILE's directory, then its `#X declare -path` dirs (a relative one is relative to FILE's directory).
decl_dirs () {
  local d; d=$(dirname "$1"); echo "$d"
  grep -E '^#X declare ' "$1" | tr -d ';' | awk '{for (i = 3; i < NF; i++) if ($i == "-path") print $(i + 1)}' \
    | while read -r q; do case "$q" in /*) echo "$q" ;; *) echo "$d/$q" ;; esac; done
}
# obj_names FILE: the object names of FILE's `#X obj` lines (no `$` names: those are only known at run time).
obj_names () { grep -E '^#X obj ' "$1" | awk '{n = $5; sub(/[;,]$/, "", n); if (n != "" && n !~ /\$/) print n}' | sort -u; }
# tag_of ROW: own | abs | none (above). Each abstraction file is read once (by its real path).
tag_of () {
  local row="$1" top todo f dirs n d a r seen
  if grep -qE "$sel" "$row"; then echo own; return; fi
  top=$(decl_dirs "$row"); todo="$row"; seen="|$(realpath "$row")|"
  while [ -n "$todo" ]; do
    f=${todo%% *}; [ "$f" = "$todo" ] && todo="" || todo=${todo#* }
    dirs="$(decl_dirs "$f") $top"
    for n in $(obj_names "$f"); do
      for d in $dirs; do
        a="$d/$n.pd"
        [ -f "$a" ] || continue
        r=$(realpath "$a")
        case "$seen" in *"|$r|"*) ;; *)
          seen="$seen$r|"
          if grep -qE "$sel" "$a"; then echo abs; return; fi
          todo="${todo:+$todo }$a" ;;
        esac
        break
      done
    done
  done
  echo none
}
if [ "${1:-}" = "--spec-flags" ]; then
  # --spec-flags SPEC...: each spec's driver flags, `-fcompat=<mode>` then spec_flags, one line per spec (no
  # pdlang, any host; exit 2 on a malformed spec)
  shift; [ $# -ge 1 ] || usage
  for s in "$@"; do
    spec_ok "$s" || { echo "irdiff_mode.sh: malformed mode spec '$s' (mode[+flag...])" >&2; exit 2; }
    f=$(spec_flags "$s"); echo "-fcompat=${s%%+*}${f:+ $f}"
  done
  exit 0
fi
if [ "${1:-}" = "--tag" ]; then
  shift; names='r|receive|metro|del|delay|pipe|line'; all=0
  case "${1:-}" in
    --sel) [ $# -ge 2 ] && [ -n "$2" ] || usage; names="$2"; shift 2 ;;
    --all) all=1; shift ;;
  esac
  [ $# -ge 1 ] || usage
  selre
  for p in "$@"; do
    [ -f "$p" ] || { echo "irdiff_mode.sh: no such patch '$p'" >&2; exit 2; }
    echo "$(tag_of "$p") $p"
  done
  exit 0
fi
# Per side: the binary, the -fcompat= mode and the extra driver flags. The one-mode form has the same mode and
# no flags on both sides; the two-mode form one binary on both.
two=0; skipped=0
if [ "${1:-}" = "--modes" ]; then
  [ $# -ge 3 ] || usage
  specs="$2"; spa="${specs%%,*}"; spb="${specs#*,}"
  [ "$spa" != "$specs" ] && spec_ok "$spa" && spec_ok "$spb" || usage
  two=1; base="$3"; new="$3"; shift 3
  mode_b="${spa%%+*}"; mode_n="${spb%%+*}"; fl_b=$(spec_flags "$spa"); fl_n=$(spec_flags "$spb")
  out="${SCRATCH_DIR:-/tmp}/irdiff_${spa}_vs_${spb}"
else
  [ $# -ge 3 ] || usage
  mode="$1"; base="$2"; new="$3"; shift 3
  mode_b="$mode"; mode_n="$mode"; fl_b=""; fl_n=""
  out="${SCRATCH_DIR:-/tmp}/irdiff_$mode"
fi
names='r|receive|metro|del|delay|pipe|line'; label=default; all=0; bt=""; lift=0; keep=0; dropw=""; droph=0
# --base-arg / --branch-arg: the extra driver arguments of one side only (header).
side_b=(); side_n=()
if [ $# -gt 0 ] && [ "${1#--}" = "$1" ]; then out="$1"; shift; fi
while [ $# -gt 0 ]; do
  case "$1" in
    --base-arg) [ $# -ge 2 ] && [ -n "$2" ] || usage; side_b+=("$2"); shift 2 ;;
    --branch-arg) [ $# -ge 2 ] && [ -n "$2" ] || usage; side_n+=("$2"); shift 2 ;;
    --sel) [ $# -ge 2 ] && [ -n "$2" ] || usage; names="$2"; label="$2"; all=0; shift 2 ;;
    --all) all=1; label=all; shift ;;
    --base-tree) [ $# -ge 2 ] && [ -n "$2" ] || usage; bt="$2"; shift 2 ;;
    --allow-lift) lift=1; shift ;;
    --keep-names) keep=1; shift ;;
    --drop-warning)
      [ $# -ge 2 ] || usage
      echo "$2" | grep -qxE '[a-z0-9]+(-[a-z0-9]+)*' \
        || { echo "irdiff_mode.sh: --drop-warning '$2' is no warning name (docs/CLI.md \"Warnings\": e.g. dollar-zero-value)" >&2; exit 2; }
      dropw="${dropw:+$dropw }$2"; shift 2 ;;
    --drop-mode-help) droph=1; shift ;;
    *) usage ;;
  esac
done
if [ -n "$bt" ]; then
  [ $two = 0 ] || usage
  [ -d "$bt" ] || { echo "irdiff_mode.sh: --base-tree '$bt' is not a directory" >&2; exit 2; }
fi
if [ $lift = 1 ]; then
  [ -n "$bt" ] && [ $two = 0 ] || usage
  if [ "$mode" = hvcc ]; then
    echo "irdiff_mode.sh: --allow-lift is refused in hvcc mode: a lift would move hvcc-mode output (C3)" >&2
    exit 2
  fi
fi
# The image's own marker (ci/Dockerfile ENV), as ci/run.sh tests it.
if [ "${PDLANG_CONTAINER:-0}" != "1" ]; then
  if [ $two = 1 ]; then
    echo "irdiff_mode.sh: run inside the build image: ci/container.sh run bash tests/tools/irdiff_mode.sh --modes $specs <pdlang> ..." >&2
  else
    echo "irdiff_mode.sh: run inside the build image: ci/container.sh run bash tests/tools/irdiff_mode.sh $mode <master> <branch> ..." >&2
  fi
  exit 2
fi
for b in "$base" "$new"; do
  if ! "$b" --version >/dev/null 2>&1; then
    echo "irdiff_mode.sh: pdlang binary '$b' does not run (\`$b --version\` failed)" >&2
    exit 2
  fi
done
selre
# The FascinationMachine rows come from $PDLANG_FM_SRC (ci/container.sh sets it when the corpus is mounted).
FM="${PDLANG_FM_SRC:-}"
[ -n "$FM" ] || echo "irdiff_mode.sh: note: PDLANG_FM_SRC unset, the FascinationMachine rows are skipped" >&2
mkdir -p "$out"
# picked P FILE: row P is listed: FILE (the file it builds) holds a selected object, or, with --base-tree, P is a
# relative path the base tree lacks (a new row is compared whatever the selection, so none is silently left out).
picked () {
  grep -qE "$sel" "$2" && return 0
  [ -n "$bt" ] || return 1
  case "$1" in /*) return 1 ;; esac
  [ ! -e "$bt/$1" ]
}
# The flat sets (header): the folders of tests/tools/irdiff-sets.txt, one per line, `#` comments and blank lines skipped.
sets=""
if [ -f tests/tools/irdiff-sets.txt ]; then
  while read -r d _; do
    case "$d" in ''|'#'*) continue ;; esac
    [ -d "$d" ] || { echo "irdiff_mode.sh: tests/tools/irdiff-sets.txt: no such folder '$d'" >&2; exit 2; }
    sets="$sets $d"
  done < tests/tools/irdiff-sets.txt
fi
# A corpus path's leading `$NAME/` or `${NAME}/` from the environment (tests/corpus/corpus.txt's header); unset: a path
# that names it and does not exist, so the row fails as a missing file.
expand_env_paths() {
  local p n
  while read -r p; do
    if [[ $p =~ ^\$(\{([A-Z_][A-Z0-9_]*)\}|([A-Z_][A-Z0-9_]*))(/.*)$ ]]; then
      n=${BASH_REMATCH[2]:-${BASH_REMATCH[3]}}
      p="${!n:-/unset-\$$n}${BASH_REMATCH[4]}"
    fi
    printf '%s\n' "$p"
  done
}
rows=$( (cat tests/corpus/corpus.txt | grep -v '^\s*#' | awk 'NF {print $1}' | expand_env_paths | while read -r p; do
           [ -f "$p" ] && picked "$p" "$p" && echo "$p"; done;
         cat tests/corpus/corpus.txt | grep -v '^\s*#' | awk 'NF {print $1}' | expand_env_paths;
         echo "$FM/FascinationMachineI.pd"; echo "$FM/FascinationMachineII.pd"; echo "$FM/FascinationMachineIII.pd"; echo "$FM/FascinationMachineIV.pd"; echo "$FM/FascinationMachineV.pd";
         for p in tests/corpus/*/probes/*.pd tests/corpus/*/probes/*/*.pd \
           crates/*/testdata/*/probes/*.pd crates/*/testdata/*/probes/*/*.pd; do
           [ -f "$p" ] && picked "$p" "$p" && echo "$p"; done;
         for d in $sets; do
           for p in "$d"/*.pd; do
             [ -f "$p" ] || continue
             # an abstraction a sibling uses (an `#X obj` of its stem) is no root patch: no row
             grep -qE "^#X obj -?[0-9]+ -?[0-9]+ $(basename "$p" .pd)( |;)" "$d"/*.pd && continue
             picked "$p" "$p" && echo "$p"; done; done) | sort -u)
# Suite rows (header): per listed patch the file a side builds (s_src) and each side's flags (s_fb, s_fn).
# in_list MODE LIST: MODE is one of LIST's comma-separated modes.
in_list () { case ",$2," in *",$1,"*) return 0 ;; esac; return 1; }
# dropped_only B C: count an identical comparison whose stderr, with the class lists masked, differed before a drop:
# with --drop-warning (same_dw) the same stderr without that drop, with --drop-mode-help (same_mh) without the help
# lines' drop (each keeping the other option's).
same_dw=0; same_mh=0
dropped_only () {
  if [ -n "$dropw" ] && [ "$(dropw='' err_of "$1" | errlist)" != "$(dropw='' err_of "$2" | errlist)" ]; then
    same_dw=$((same_dw + 1))
  fi
  if [ "$droph" = 1 ] && [ "$(droph=0 err_of "$1" | errlist)" != "$(droph=0 err_of "$2" | errlist)" ]; then
    same_mh=$((same_mh + 1))
  fi
}
declare -A s_src s_fb s_fn
srows=""; nsuite=0; csuite=0; dsuite=0
if [ -d tests/cases ] && [ -f tests/tools/irrows.py ]; then
  # The suite step under the scratch dir's lock (header), released once the copies are made.
  lock="${SCRATCH_DIR:-/tmp}/.irdiff_suite.lock"
  if command -v flock >/dev/null 2>&1; then exec 9>"$lock" && flock 9; fi
  if ! python3 tests/tools/irrows.py tests >"$out/suite.rows"; then
    echo "irdiff_mode.sh: tests/tools/irrows.py failed: the suite rows are not listed" >&2; exit 2
  fi
  rm -rf "$out/suite"; mkdir -p "$out/suite"; copies=""
  while IFS="$(printf '\t')" read -r p ms rv ext cpy; do
    in_list "$mode_b" "$ms" && in_list "$mode_n" "$ms" || continue
    nm=$(basename "$p" .pd); src="$p"
    case "$cpy" in
      tap) src="$out/suite/tap/$nm.pd"; copies="$copies tap/$nm.pd" ;;
      sf) src="$out/suite/sf/$nm.pd"; copies="$copies sf/$nm.pd snd/.made" ;;
    esac
    fb=""; fn=""
    in_list "$mode_b" "$rv" && fb=--host-receive-all
    in_list "$mode_n" "$rv" && fn=--host-receive-all
    if [ "$ext" != - ]; then fb="${fb:+$fb }--ext-path=$PWD/$ext"; fn="${fn:+$fn }--ext-path=$PWD/$ext"; fi
    s_src[$p]="$src"; s_fb[$p]="$fb"; s_fn[$p]="$fn"; srows="$srows $p"
  done <"$out/suite.rows"
  # The tap and sound-file copies, made by the suite's own rules (tests/rules.mk) in $out/suite.
  # shellcheck disable=SC2086  # $copies is a list of make targets without spaces
  if [ -n "$copies" ]; then
    make -s -C "$out/suite" -f "$PWD/tests/rules.mk" TESTS="$PWD/tests" ROWS= $copies >"$out/suite.make.log" 2>&1
    mrc=$?
    if [ $mrc != 0 ]; then
      echo "irdiff_mode.sh: making the suite's tap / sf copies failed (make exit $mrc; $out/suite.make.log, last lines:)" >&2
      tail -n 20 "$out/suite.make.log" >&2; exit 2
    fi
  fi
  { exec 9>&-; } 2>/dev/null
  srows=$(for p in $srows; do picked "$p" "${s_src[$p]}" && echo "$p"; done)
fi
# The rows listed above (h_row), apart from the suite's: a suite row that is one of them keeps its every kind.
declare -A h_row
for p in $rows; do h_row[$p]=1; done
rows=$(printf '%s\n%s\n' "$rows" "$srows" | grep . | sort -u)
n=0; same=0; same_el=0; same_nm=0; diffs=0; nerr=0; nsel=0; grouped=""; nnew=0; dnew=0; nlift=0; nmoved=0; nkeep=0
if [ $keep = 1 ]; then rm -rf "$out/names"; mkdir -p "$out/names"; fi
for p in $rows; do
  [ -f "$p" ] || continue
  n=$((n + 1)); tag=""; rk=""; lk=""; mk=""; isnew=0
  # A suite row's driver kinds build s_src[$p] with each side's flags; it has no render kind unless it is also a
  # row listed above (a tests/corpus/corpus.txt row under tests/patches/), whose render kinds build $p as any row's do.
  src="$p"; xb=""; xn=""; kinds="drv mul muls ctx ctxr arm"; suite=0
  if [ -n "${s_src[$p]+x}" ]; then
    src="${s_src[$p]}"; xb="${s_fb[$p]}"; xn="${s_fn[$p]}"; suite=1; nsuite=$((nsuite + 1))
    [ -n "${h_row[$p]+x}" ] || kinds="drv arm"
  fi
  # --base-tree: a relative path the base tree lacks is a new row (labelled, not skipped); an absolute one never is.
  if [ -n "$bt" ]; then
    case "$p" in /*) ;; *) [ -e "$bt/$p" ] || { isnew=1; tag=new; nnew=$((nnew + 1)); } ;; esac
  fi
  grep -qE "$sel" "$src" && nsel=$((nsel + 1))
  k=$(echo "$p" | tr '/' '_')
  c0=$((same + diffs)); d0=$diffs
  nn=$(grep -c ' noise~' "$p"); seeds=$(seq -s, 1 "$nn" 2>/dev/null)
  hs="${p%.pd}.hvseed.txt"; rs=""
  [ -f "$hs" ] && rs=$(tr -s ' \n' ',' < "$hs" | sed 's/,$//')
  # The render kinds' receive rule: --host-receive-all, except on a row whose folder holds `<stem>.default-receive`
  # (tests/tools/plibpd.py's default_receive marker), which is built under the default rule as its gate builds it.
  hr=--host-receive-all
  [ -f "${p%.pd}.default-receive" ] && hr=""
  # --keep-names: each side's -O0 driver IR with its value names (header), compared with nothing.
  if [ $keep = 1 ]; then
    nkeep=$((nkeep + 1))
    for who in base new; do
      bin=$base; m=$mode_b; fl=$fl_b; x=$xb; sa=(${side_b[@]+"${side_b[@]}"})
      [ $who = new ] && { bin=$new; m=$mode_n; fl=$fl_n; x=$xn; sa=(${side_n[@]+"${side_n[@]}"}); }
      f="$out/names/$k.$who"
      rm -f "$f.ll"
      # shellcheck disable=SC2086  # $fl and $x as in the drv kind below
      "$bin" -S -emit-llvm -O0 "-fcompat=$m" $fl $x ${sa[@]+"${sa[@]}"} "$src" -o "$f.ll" >/dev/null 2>"$f.err"; echo $? >"$f.rc"
    done
  fi
  for kind in $kinds; do
    [ $kind = muls ] && [ "$nn" = 0 ] && continue
    [ $kind = ctxr ] && [ -z "$rs" ] && continue
    # The render kinds take no -f flag: a two-mode spec with one, or a --base-arg / --branch-arg, skips them (rc
    # files removed, so the exit-0 counts below do not count a stale run).
    if [ -n "$fl_b$fl_n" ] || [ ${#side_b[@]} -gt 0 ] || [ ${#side_n[@]} -gt 0 ]; then
      case $kind in mul|muls|ctx|ctxr) skipped=$((skipped + 1)); rm -f "$out/$k.$kind".*.rc; continue ;; esac
    fi
    for who in base new; do
      bin=$base; m=$mode_b; fl=$fl_b; x=$xb; sa=(${side_b[@]+"${side_b[@]}"})
      [ $who = new ] && { bin=$new; m=$mode_n; fl=$fl_n; x=$xn; sa=(${side_n[@]+"${side_n[@]}"}); }
      f="$out/$k.$kind.$who"
      rm -f "$f.ll"
      # $fl is zero or more -f<flag> words (spec_ok: no spaces or globs), $x a suite row's render.sh flags (words
      # without spaces: the worktree's path has none) and $hr one word or none, so all three are left unquoted.
      # shellcheck disable=SC2086
      case $kind in
        drv)  "$bin" -S -emit-llvm "-fcompat=$m" $fl $x ${sa[@]+"${sa[@]}"} "$src" -o "$f.ll" >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        mul)  "$bin" render-emit-mul "$p" "$f.o" "$f.ll" "-fcompat=$m" $hr >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        muls) "$bin" render-emit-mul "$p" "$f.o" "$f.ll" "--noise-seed=$seeds" "-fcompat=$m" $hr >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        ctx)  "$bin" render-emit-ctx "$p" "$f.o" "$f.ll" "-fcompat=$m" $hr >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        ctxr) "$bin" render-emit-ctx "$p" "$f.o" "$f.ll" "--random-seed=$rs" "-fcompat=$m" $hr >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        arm)  "$bin" -S -emit-llvm "-fcompat=$m" $fl $x ${sa[@]+"${sa[@]}"} --target=thumbv7em-none-eabihf "$src" -o "$f.ll" >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
      esac
      [ -f "$f.ll" ] || : >"$f.ll"
    done
    b="$out/$k.$kind.base"; c="$out/$k.$kind.new"
    # ll: 1 the IR text is byte-identical, 2 identical only under ll_names (renamed only on a byte-wise difference
    # with equal exit codes), 0 otherwise.
    ll=0
    if cmp -s "$b.ll" "$c.ll"; then ll=1
    elif cmp -s "$b.rc" "$c.rc" && [ "$(ll_names "$b.ll")" = "$(ll_names "$c.ll")" ]; then ll=2
    fi
    # so: 1 when the IR text (as ll counts it) and the exit code are equal, so a differing comparison differs in its
    # stderr only (counted stderr-only=, whatever its tag).
    so=0
    [ $ll != 0 ] && cmp -s "$b.rc" "$c.rc" && so=1
    if [ $ll != 0 ] && cmp -s "$b.rc" "$c.rc" && [ "$(err_of "$b.err")" = "$(err_of "$c.err")" ]; then
      same=$((same + 1)); [ $ll = 2 ] && same_nm=$((same_nm + 1)); dropped_only "$b.err" "$c.err"
    elif [ $ll != 0 ] && cmp -s "$b.rc" "$c.rc" \
         && [ "$(err_of "$b.err" | errlist)" = "$(err_of "$c.err" | errlist)" ]; then
      same=$((same + 1)); same_el=$((same_el + 1)); [ $ll = 2 ] && same_nm=$((same_nm + 1)); dropped_only "$b.err" "$c.err"
    elif [ $lift = 1 ] && [ $isnew = 0 ] && [ "$(cat "$b.rc")" != 0 ] && [ "$(cat "$c.rc")" = 0 ]; then
      # --allow-lift: the base refused the row, the branch compiles it (a lowered form).
      lk="${lk:+$lk,}$kind"
      diffs=$((diffs + 1)); nlift=$((nlift + 1)); echo "DIFF $kind $p (rc $(cat "$b.rc") vs $(cat "$c.rc")) tag=lifted"
    elif [ $lift = 1 ] && [ $isnew = 0 ] && [ $ll != 0 ] && [ "$(cat "$b.rc")" != 0 ] && cmp -s "$b.rc" "$c.rc"; then
      # --allow-lift: refused on both sides with the same code and IR, only the refusal text changed (the lifted box's
      # refusal gives way to the next refused box's); each side's first `error:` line is printed to be read.
      mk="${mk:+$mk,}$kind"
      diffs=$((diffs + 1)); nmoved=$((nmoved + 1)); nerr=$((nerr + so)); echo "DIFF $kind $p (rc $(cat "$b.rc") vs $(cat "$c.rc")) tag=moved"
      echo "  base: $(err_of "$b.err" | grep -m1 'error:' || echo '(no error: line)')"
      echo "  new:  $(err_of "$c.err" | grep -m1 'error:' || echo '(no error: line)')"
    else
      [ -n "$tag" ] || tag=$(tag_of "$src")
      rk="${rk:+$rk,}$kind"
      diffs=$((diffs + 1)); dnew=$((dnew + isnew)); nerr=$((nerr + so)); echo "DIFF $kind $p (rc $(cat "$b.rc") vs $(cat "$c.rc")) tag=$tag"
    fi
  done
  if [ $suite = 1 ]; then csuite=$((csuite + same + diffs - c0)); dsuite=$((dsuite + diffs - d0)); fi
  [ -n "$rk" ] && grouped="$grouped$tag $p $rk
"
  [ -n "$lk" ] && grouped="${grouped}lifted $p $lk
"
  [ -n "$mk" ] && grouped="${grouped}moved $p $mk
"
done
if [ $two = 1 ]; then
  echo "modes=$specs sel=$label rows=$n (with a selected object: $nsel) comparisons=$((same + diffs)) identical=$same same-errlist=$same_el same-names=$same_nm differing=$diffs skipped=$skipped stderr-only=$nerr"
elif [ ${#side_b[@]} -gt 0 ] || [ ${#side_n[@]} -gt 0 ]; then
  echo "mode=$mode sel=$label rows=$n (with a selected object: $nsel) comparisons=$((same + diffs)) identical=$same same-errlist=$same_el same-names=$same_nm differing=$diffs skipped=$skipped stderr-only=$nerr"
else
  echo "mode=$mode sel=$label rows=$n (with a selected object: $nsel) comparisons=$((same + diffs)) identical=$same same-errlist=$same_el same-names=$same_nm differing=$diffs stderr-only=$nerr"
fi
tags="own abs none"
if [ -n "$bt" ]; then
  if [ $lift = 1 ]; then
    echo "base-tree $bt: new-rows=$nnew differing-new=$dnew lifted=$nlift moved=$nmoved differing-outside-new=$((diffs - dnew - nlift - nmoved))"
    tags="new lifted moved $tags"
  else
    echo "base-tree $bt: new-rows=$nnew differing-new=$dnew differing-outside-new=$((diffs - dnew))"
    tags="new $tags"
  fi
fi
echo "suite: rows=$nsuite comparisons=$csuite differing=$dsuite"
if [ ${#side_b[@]} -gt 0 ] || [ ${#side_n[@]} -gt 0 ]; then
  echo "side-args: base ${side_b[*]:-(none)}; branch ${side_n[*]:-(none)}"
fi
if [ $keep = 1 ]; then
  echo "keep-names $out/names: rows=$nkeep base-exit0=$(cat "$out"/names/*.base.rc 2>/dev/null | grep -c '^0$') new-exit0=$(cat "$out"/names/*.new.rc 2>/dev/null | grep -c '^0$')"
fi
[ -z "$dropw" ] || echo "drop-warning $(echo "$dropw" | tr ' ' ','): identical-once-dropped=$same_dw"
[ "$droph" = 0 ] || echo "drop-mode-help: identical-once-dropped=$same_mh"
for kind in drv mul muls ctx ctxr arm; do
  echo "$kind: exit 0 on $(cat "$out"/*.$kind.new.rc 2>/dev/null | grep -c '^0$') rows"
done
if [ $lift = 1 ]; then
  echo "differing rows by tag (new: the row is not in the base tree; lifted: the base refused the row, the branch compiles it; moved: both refuse it with the same code, the refusal text changed; own: the row's file holds a selected object; abs: only an abstraction it uses; none: neither):"
elif [ -n "$bt" ]; then
  echo "differing rows by tag (new: the row is not in the base tree; own: the row's file holds a selected object; abs: only an abstraction it uses; none: neither):"
else
  echo "differing rows by tag (own: the row's file holds a selected object; abs: only an abstraction it uses; none: neither):"
fi
# shellcheck disable=SC2086  # $tags is a fixed list of words
for t in $tags; do printf '%s' "$grouped" | grep "^$t "; done
# shellcheck disable=SC2086
for t in $tags; do echo "tag $t: $(printf '%s' "$grouped" | grep -c "^$t ") rows"; done
[ $((diffs - dnew - nlift - nmoved)) = 0 ]
