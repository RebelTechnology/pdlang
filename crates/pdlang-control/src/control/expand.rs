//! Static-path expansion of libs/pd abstractions and heavy-language objects into `@hv` primitive templates.

use super::prims::{PD_LIST_FROMSYM, PD_LIST_TOSYM, PD_UNTIL};
use super::{
    bng_names_empty, case_hash, cerr, lib_template, table_ref, Arg, HashSet, Node, NodeKind,
    HV_CAST_B, HV_CEIL, HV_FLOOR, HV_IF, HV_LIST, HV_PACK, HV_RANDOM, HV_SLICE, HV_SWITCH,
    HV_TABLEN, HV_TABREAD, HV_TABWRITE, HV_UNUSED_INLET, HV_VAR, LIB_MAKENOTE, LIB_RANDOM,
    LIB_STRIPNOTE, LIB_TGL, LIST_TYPES, PD_DBTOPOW, PD_DBTORMS, PD_FTOM, PD_MTOF, PD_POWTODB,
    PD_RANDOM, PD_RMSTODB, PD_STRIPNOTE, SYMBOL_HASH_ARG_REFUSAL, SYMBOL_HASH_ARG_REFUSAL_PD,
};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::OutletIdx;

/// One object of an expansion template.
#[derive(Clone, Debug)]
pub(super) enum TObj {
    /// A comment of the abstraction (keeps the transcribed indices verbatim).
    Skip,
    /// An abstraction inlet / outlet, with its port number (pd2hv orders an
    /// abstraction's inlets and outlets by x position).
    Inlet(usize),
    Outlet(OutletIdx),
    /// An object (class name + args).
    Obj(String, Vec<Arg>),
    /// A message box (body tokens).
    Msg(Vec<String>),
    /// An object whose RAW body tokens matter (`print <label> ...`:
    /// `print_label` reads the first body token): class name + tokens.
    ObjBody(String, Vec<String>),
}

/// An expansion: objects + connections `(src, outlet, dst, inlet)` in the
/// abstraction's connection order.
#[derive(Clone, Debug)]
pub(super) struct Tmpl {
    pub(super) objs: Vec<TObj>,
    pub(super) conns: Vec<(usize, usize, usize, usize)>,
}

impl Tmpl {
    pub(super) fn n_ports(&self, inlet: bool) -> usize {
        self.objs
            .iter()
            .filter_map(|o| match (o, inlet) {
                (TObj::Inlet(j), true) => Some(j + 1),
                (TObj::Outlet(j), false) => Some(j.index() + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
}

fn o(name: &str, args: &[f64]) -> TObj {
    TObj::Obj(
        name.to_string(),
        args.iter().map(|v| Arg::Num(*v)).collect(),
    )
}
fn os(name: &str, args: &[&str]) -> TObj {
    TObj::Obj(
        name.to_string(),
        args.iter().map(|s| Arg::Sym(s.to_string())).collect(),
    )
}
fn m(body: &str) -> TObj {
    TObj::Msg(body.split_whitespace().map(|t| t.to_string()).collect())
}
fn tmpl(objs: Vec<TObj>, conns: &[(usize, usize, usize, usize)]) -> Tmpl {
    Tmpl {
        objs,
        conns: conns.to_vec(),
    }
}

/// The `\$k` values of an abstraction (`@hv_arg \$k <name> float <default>`):
/// creation args where given (numbers only), else the defaults. A non-number's refusal in the pd modes' words when
/// `pd`.
fn abs_args(n: &Node, defaults: &[f64], pd: bool) -> Result<Vec<f64>, Diag> {
    if n.args.len() > defaults.len() {
        return Err(cerr::<Diag>(
            n,
            &format!(
                "`{}` takes at most {} creation arg(s) in hvcc's libs/pd abstraction (extra args \
                 are not verified)",
                n.name,
                defaults.len()
            ),
        )
        .code(Code::BadArgument));
    }
    let mut v = defaults.to_vec();
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) if x.is_finite() => v[i] = *x,
            _ => {
                let why = if pd {
                    "is not a number: vanilla Pd does not create the box (its creation arguments are floats: Pd \
                     posts \"bad arguments for message ...\" and \"... couldn't create\", src/m_class.c \
                     `pd_typedmess`)"
                } else {
                    "is not a finite number (hvcc's `@hv_arg` is a float)"
                };
                return Err(cerr::<Diag>(
                    n,
                    &format!("`{}` creation arg {} {}", n.name, i + 1, why),
                )
                .code(Code::BadArgument));
            }
        }
    }
    Ok(v)
}

/// The expansion of one value object, or `None` for a heavy primitive / a class
/// that is not expanded. Templates are transcribed from
/// `hvcc/interpreters/pd2hv/libs/pd/<name>.pd` with the file's object indices
/// (comments kept as `Skip`); `pd @hv_obj <t> ...` sub-patches are the heavy
/// object `<t>` (pd2hv ignores their canvas). A refusal in hvcc mode's words ([`expansion_in`]).
#[cfg(test)]
pub(super) fn expansion(n: &Node, has_input: bool) -> Result<Option<Tmpl>, Diag> {
    expansion_in(n, has_input, false)
}

/// [`expansion`], a refusal in the pd modes' words when `pd`.
fn expansion_in(n: &Node, has_input: bool, pd: bool) -> Result<Option<Tmpl>, Diag> {
    let t = match n.name.as_str() {
        // libs/pd/f.pd, float.pd: inlet(x13) -> __var in 0, inlet(x124) -> in 1.
        "f" | "float" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Skip,
                    o(HV_VAR, &[a[0]]),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                ],
                &[(1, 0, 2, 0), (3, 0, 1, 0), (4, 0, 1, 1)],
            )
        }
        // libs/pd/symbol.pd = float.pd's shape: inlet(x13) -> `__var \$1` in 0,
        // inlet(x124) -> in 1, one outlet. hvcc's `__var` arg is `value_type: auto`
        // (heavy.ir.json): measured
        // `symbol 0` / `symbol 2.5` / a bare `symbol` -> cVar_init_f(k), `symbol foo`
        // -> cVar_init_s (HV_MSG_HASH). A numeric `symbol` is therefore `f` at run time.
        "symbol" => {
            if let Some(Arg::Sym(_)) = n.args.first() {
                let why = if pd {
                    SYMBOL_HASH_ARG_REFUSAL_PD
                } else {
                    SYMBOL_HASH_ARG_REFUSAL
                };
                return Err(cerr::<Diag>(n, why)
                    .code(Code::SymbolValue)
                    .id("SYMBOL_HASH_ARG_REFUSAL"));
            }
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    o(HV_VAR, &[a[0]]),
                    TObj::Inlet(1),
                    TObj::Skip,
                ],
                &[(0, 0, 2, 0), (2, 0, 1, 0), (3, 0, 2, 1)],
            )
        }
        // libs/pd/i.pd: `int \$1` between two inlets and an outlet.
        "i" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Skip,
                    o("int", &[a[0]]),
                ],
                &[(0, 0, 4, 0), (1, 0, 4, 1), (4, 0, 2, 0)],
            )
        }
        // libs/pd/int.pd
        "int" => int_tmpl(abs_args(n, &[0.0], pd)?[0]),
        // libs/pd/change.pd (`pd @hv_obj if` with no arg: heavy.lang `if` k 0)
        "change" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    o(HV_IF, &[0.0]),
                    os("t", &["f", "f"]),
                    TObj::Outlet(OutletIdx::new(0)),
                    os("route", &["bang", "set"]),
                    o("!=", &[a[0]]),
                    TObj::Skip,
                    TObj::Inlet(0),
                    os("t", &["f", "f"]),
                    o("f", &[a[0]]),
                ],
                &[
                    (0, 1, 1, 0),
                    (1, 0, 8, 0),
                    (1, 1, 4, 1),
                    (3, 0, 8, 0),
                    (3, 1, 4, 1),
                    (3, 1, 8, 1),
                    (3, 2, 7, 0),
                    (4, 0, 0, 1),
                    (6, 0, 3, 0),
                    (7, 0, 0, 0),
                    (7, 1, 4, 0),
                    (8, 0, 2, 0),
                ],
            )
        }
        // libs/pd/moses.pd (`pd @hv_obj __if`: heavy.ir `__if` k 0)
        "moses" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Outlet(OutletIdx::new(1)),
                    o(">=", &[a[0]]),
                    TObj::Skip,
                    os("t", &["a", "a"]),
                    o(HV_IF, &[0.0]),
                ],
                &[
                    (0, 0, 6, 0),
                    (1, 0, 4, 1),
                    (4, 0, 7, 1),
                    (6, 0, 7, 0),
                    (6, 1, 4, 0),
                    (7, 0, 2, 0),
                    (7, 1, 3, 0),
                ],
            )
        }
        // libs/pd/spigot.pd
        "spigot" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Skip,
                    o(HV_IF, &[a[0]]),
                ],
                &[(0, 0, 4, 0), (1, 0, 4, 1), (4, 1, 2, 0)],
            )
        }
        // libs/pd/swap.pd (`pd @hv_obj __switchcase bang`: HvSwitchcase, not route)
        "swap" => {
            let a = abs_args(n, &[0.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Outlet(OutletIdx::new(1)),
                    o("f", &[]),
                    os("t", &["b", "b"]),
                    os("t", &["b", "f"]),
                    o("f", &[a[0]]),
                    os(HV_SWITCH, &["bang"]),
                    TObj::Skip,
                ],
                &[
                    (0, 0, 8, 0),
                    (1, 0, 7, 1),
                    (4, 0, 3, 0),
                    (5, 0, 7, 0),
                    (5, 1, 4, 0),
                    (6, 0, 7, 0),
                    (6, 1, 4, 0),
                    (7, 0, 2, 0),
                    (8, 0, 5, 0),
                    (8, 1, 6, 0),
                ],
            )
        }
        // libs/pd/clip.pd (inlets by x: x14 = 0, x61 = 1, x104 = 2)
        "clip" => {
            let a = abs_args(n, &[0.0, 1.0], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(1),
                    TObj::Inlet(2),
                    TObj::Skip,
                    TObj::Skip,
                    o("min", &[a[1]]),
                    o("max", &[a[0]]),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Inlet(0),
                ],
                &[
                    (0, 0, 5, 1),
                    (1, 0, 4, 1),
                    (4, 0, 5, 0),
                    (5, 0, 6, 0),
                    (7, 0, 4, 0),
                ],
            )
        }
        // libs/pd/mtof.pd
        "mtof" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    TObj::Skip,
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    o("*", &[440.0]),
                    o("-", &[69.0]),
                    o("/", &[12.0]),
                    o("pow", &[1.0]),
                    m("2"),
                    os("t", &["a", "a"]),
                ],
                &[
                    (1, 0, 4, 0),
                    (3, 0, 2, 0),
                    (4, 0, 5, 0),
                    (5, 0, 8, 0),
                    (6, 0, 3, 0),
                    (7, 0, 6, 0),
                    (8, 0, 7, 0),
                    (8, 1, 6, 1),
                ],
            )
        }
        // libs/pd/ftom.pd (`pd @hv_obj __log2` = HLangUnop `__log2`)
        "ftom" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    o("/", &[440.0]),
                    o("*", &[12.0]),
                    o("+", &[69.0]),
                    TObj::Skip,
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    m("-1500"),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log2", &[]),
                ],
                &[
                    (0, 0, 6, 0),
                    (2, 0, 10, 0),
                    (3, 0, 4, 0),
                    (4, 0, 1, 0),
                    (6, 0, 9, 0),
                    (6, 1, 7, 0),
                    (7, 0, 9, 1),
                    (8, 0, 1, 0),
                    (9, 0, 8, 0),
                    (9, 1, 2, 0),
                    (10, 0, 3, 0),
                ],
            )
        }
        // libs/pd/dbtopow.pd
        "dbtopow" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    m("10"),
                    o("pow", &[]),
                    o("-", &[100.0]),
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    m("0"),
                    o("min", &[870.0]),
                    os("t", &["a", "a"]),
                    o(HV_IF, &[0.0]),
                    o("/", &[10.0]),
                ],
                &[
                    (0, 0, 1, 0),
                    (1, 0, 4, 0),
                    (2, 0, 11, 0),
                    (3, 0, 5, 0),
                    (5, 0, 10, 0),
                    (5, 1, 6, 0),
                    (6, 0, 10, 1),
                    (7, 0, 4, 0),
                    (8, 0, 2, 0),
                    (9, 0, 0, 0),
                    (9, 1, 1, 1),
                    (10, 0, 7, 0),
                    (10, 1, 8, 0),
                    (11, 0, 9, 0),
                ],
            )
        }
        // libs/pd/dbtorms.pd
        "dbtorms" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    m("10"),
                    o("pow", &[]),
                    o("-", &[100.0]),
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    o("min", &[485.0]),
                    m("0"),
                    o(HV_IF, &[0.0]),
                    o("/", &[20.0]),
                    os("t", &["a", "a"]),
                ],
                &[
                    (0, 0, 1, 0),
                    (1, 0, 4, 0),
                    (2, 0, 10, 0),
                    (3, 0, 5, 0),
                    (5, 0, 9, 0),
                    (5, 1, 6, 0),
                    (6, 0, 9, 1),
                    (7, 0, 2, 0),
                    (8, 0, 4, 0),
                    (9, 0, 8, 0),
                    (9, 1, 7, 0),
                    (10, 0, 11, 0),
                    (11, 0, 0, 0),
                    (11, 1, 1, 1),
                ],
            )
        }
        // libs/pd/powtodb.pd (`pd @hv_obj __log10` = HLangUnop `__log10`)
        "powtodb" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    os("t", &["f", "f"]),
                    m("0"),
                    o("+", &[100.0]),
                    o("max", &[0.0]),
                    o(">", &[0.0]),
                    o("*", &[10.0]),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log10", &[]),
                ],
                &[
                    (0, 0, 2, 0),
                    (2, 0, 8, 0),
                    (2, 1, 6, 0),
                    (3, 0, 1, 0),
                    (4, 0, 5, 0),
                    (5, 0, 1, 0),
                    (6, 0, 8, 1),
                    (7, 0, 4, 0),
                    (8, 0, 3, 0),
                    (8, 1, 9, 0),
                    (9, 0, 7, 0),
                ],
            )
        }
        // libs/pd/rmstodb.pd
        "rmstodb" => {
            abs_args(n, &[], pd)?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    os("t", &["f", "f"]),
                    m("0"),
                    o("*", &[20.0]),
                    o("+", &[100.0]),
                    o("max", &[0.0]),
                    o(">", &[0.0]),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log10", &[]),
                ],
                &[
                    (0, 0, 2, 0),
                    (2, 0, 8, 0),
                    (2, 1, 7, 0),
                    (3, 0, 1, 0),
                    (4, 0, 5, 0),
                    (5, 0, 6, 0),
                    (6, 0, 1, 0),
                    (7, 0, 8, 1),
                    (8, 0, 3, 0),
                    (8, 1, 9, 0),
                    (9, 0, 4, 0),
                ],
            )
        }
        "sel" | "select" | "route" => sel_route_tmpl(n, true)?,
        // PdUnpackObject.to_hv: for i in reversed(range(N)): slice i 1 (inlet ->
        // slice_i, slice_i -> outlet i), so the inlet fans out to slice N-1 first.
        "unpack" => {
            // On the compile path hvcc mode only: the pd modes' front end writes in Pd's `0 0` first
            // (`desugar::PD_BARE_CONTROL`).
            if n.args.is_empty() {
                return Err(cerr::<Diag>(
                    n,
                    "`unpack` needs at least one argument (hvcc: \"Unpack requires at least one \
                     argument.\")",
                )
                .code(Code::BadArgument));
            }
            let k = n.args.len();
            let mut objs = vec![TObj::Inlet(0)];
            let mut conns = Vec::new();
            for i in (0..k).rev() {
                let x = objs.len();
                objs.push(o(HV_SLICE, &[i as f64, 1.0]));
                objs.push(TObj::Outlet(OutletIdx::new(i)));
                conns.push((0, 0, x, 0));
                conns.push((x, 0, x + 1, 0));
            }
            Tmpl { objs, conns }
        }
        // PdPackObject: `__pack` with `values` (no args: [0.0, 0.0]; a number;
        // `f` / `float`, or `s` / `symbol` after the first, -> 0.0).
        "pack" => {
            let mut vals = Vec::new();
            if n.args.is_empty() {
                vals = vec![0.0, 0.0];
            }
            for (i, a) in n.args.iter().enumerate() {
                match a {
                    Arg::Num(v) if v.is_finite() => vals.push(*v),
                    Arg::Sym(s) if s == "f" || s == "float" => vals.push(0.0),
                    Arg::Sym(s) if i > 0 && (s == "s" || s == "symbol") => vals.push(0.0),
                    _ => {
                        return Err(cerr::<Diag>(
                            n,
                            &format!(
                                "`pack` argument {} is not supported (hvcc: \
                                 ERROR_PACK_FLOAT_ARGUMENTS)",
                                i + 1
                            ),
                        )
                        .code(Code::BadArgument))
                    }
                }
            }
            let k = vals.len();
            let mut objs: Vec<TObj> = (0..k).map(TObj::Inlet).collect();
            // A slot declared `s` / `symbol` keeps that marker as its arg
            // (its value is still 0.0, `Sim::prim` reads `as_num` -> 0.0); only such
            // a slot may store a symbol (test_pack_symbol, cPack_onMessage inlet j>0).
            let pargs: Vec<Arg> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| match n.args.get(i) {
                    Some(Arg::Sym(s)) if i > 0 && (s == "s" || s == "symbol") => {
                        Arg::Sym("s".to_string())
                    }
                    _ => Arg::Num(*v),
                })
                .collect();
            objs.push(TObj::Obj(HV_PACK.to_string(), pargs));
            objs.push(TObj::Outlet(OutletIdx::new(0)));
            let mut conns: Vec<(usize, usize, usize, usize)> =
                (0..k).map(|j| (j, 0, k, j)).collect();
            conns.push((k, 0, k + 1, 0));
            Tmpl { objs, conns }
        }
        // libs/pd/list.pd = inlet(x55) -> `pd @hv_obj __list \$1` in 0,
        // inlet(x192) -> in 1; its outlets 0/1/2 -> outlet x55 / x123 / x192. Only
        // `\$1` (`@hv_arg \$1 type string append false`) reaches `__list`.
        "list" => {
            let ty = match n.args.as_slice() {
                [] => "append".to_string(),
                [Arg::Sym(s)] if LIST_TYPES.contains(&s.as_str()) => s.clone(),
                [Arg::Sym(s), _, ..] if LIST_TYPES.contains(&s.as_str()) => {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "`list {}` with creation args after the sub-selector: hvcc's \
                             libs/pd/list.pd passes only `$1` to `__list` and drops the rest \
                             (Pd would use them), so it is not supported",
                            s
                        ),
                    )
                    .code(Code::ListFunction))
                }
                // ir2c upper-cases the type, so `list APPEND` /
                // `list Split` are HV_LIST_APPEND / HV_LIST_SPLIT in hvcc's C: hvcc compiles them as `list
                // append` / `list split`. Pd's list sub-selectors are lower case (batch 16: vanilla rejects these
                // forms), so pdlang does not accept a case variant.
                [Arg::Sym(s), ..] if is_list_case_variant(s) => {
                    return Err(list_case_refusal(n, s, pd).code(Code::ListFunction));
                }
                [a, ..] => {
                    let t = match a {
                        Arg::Sym(s) => s.clone(),
                        Arg::Num(v) => format!("{}", v),
                    };
                    let why = if pd {
                        format!(
                            "`list {t}`: vanilla Pd has no list function `{t}`: it posts \"list {t}: unknown \
                             function\" and creates no box (src/x_list.c `list_new`), so pdlang refuses it too"
                        )
                    } else {
                        format!(
                            "`list {t}`: hvcc's `__list` has no type `{t}` (its types: append prepend split \
                             store trim length), so it is not supported"
                        )
                    };
                    return Err(cerr::<Diag>(n, &why).code(Code::ListFunction));
                }
            };
            list_tmpl(vec![Arg::Sym(ty)])
        }
        // libs/pd/until.pd, object for object (file indices 0..18) and
        // connection for connection (file order). Inlets by x: obj 0 (x39) = 0,
        // obj 10 (x170) = 1; one outlet (obj 6).
        "until" => {
            // un13: until.pd has no `$n` and no @hv_arg: hvcc parses
            // `[until 5]` as the same graph as `[until]`, so any creation args are ignored, as hvcc does.
            tmpl(
                vec![
                    TObj::Inlet(0),                  // 0 inlet
                    os("t", &["f", "f"]),            // 1
                    o("spigot", &[0.0]),             // 2
                    o("<", &[]),                     // 3
                    o("f", &[]),                     // 4
                    o("+", &[1.0]),                  // 5
                    TObj::Outlet(OutletIdx::new(0)), // 6 outlet
                    o("moses", &[1.0]),              // 7
                    o("int", &[]),                   // 8
                    os("t", &["f", "b"]),            // 9
                    TObj::Inlet(1),                  // 10 inlet
                    m("0"),                          // 11
                    os("t", &["f", "b"]),            // 12
                    m("1"),                          // 13
                    o("spigot", &[1.0]),             // 14
                    m("input needs to be >= 1"),     // 15
                    TObj::ObjBody(
                        "print".to_string(),
                        vec!["(heavy)".into(), "until".into(), "error".into()],
                    ), // 16
                    o("f", &[0.0]),                  // 17
                    os("t", &["b", "f"]),            // 18
                ],
                &[
                    (0, 0, 12, 0),
                    (1, 0, 2, 0),
                    (1, 1, 3, 0),
                    (2, 0, 9, 0),
                    (3, 0, 2, 1),
                    (4, 0, 1, 0),
                    (5, 0, 4, 0),
                    (7, 0, 15, 0),
                    (7, 1, 18, 0),
                    (8, 0, 7, 0),
                    (9, 0, 14, 0),
                    (9, 1, 6, 0),
                    (10, 0, 11, 0),
                    (11, 0, 14, 1),
                    (12, 0, 8, 0),
                    (12, 1, 13, 0),
                    (13, 0, 14, 1),
                    (14, 0, 5, 0),
                    (15, 0, 16, 0),
                    (17, 0, 4, 0),
                    (18, 0, 17, 0),
                    (18, 1, 3, 1),
                ],
            )
        }
        // libs/pd/bng.pd: inlet -> `@hv_obj __cast_b` -> outlet (an input-less bng
        // stays the inert static source).
        "bng" if has_input => tmpl(
            vec![
                TObj::Inlet(0),
                o(HV_CAST_B, &[]),
                TObj::Outlet(OutletIdx::new(0)),
            ],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        // libs/pd/stripnote.pd, random.pd, makenote.pd, expanded from their
        // VERBATIM text (`lib_template`, as the queue path does): `\$k` takes
        // the creation arg, else the `@hv_arg` default.
        "stripnote" | "random" | "makenote" => {
            let (src, defaults) = static_lib(&n.name).expect("a static lib");
            abs_args(n, defaults, pd)?;
            heavy_lang_names(lib_template(src, n)?)?
        }
        // libs/pd/tgl.pd (`[f 1]` -> outlet, `[f 1]` -> `[== 0]` -> its cold
        // inlet). pd2hv passes the GUI record's args to tgl.pd, which has no `\$k`, so
        // they are dropped (the send / receive names are checked by the caller).
        "tgl" if has_input => {
            let mut bare = n.clone();
            bare.args.clear();
            heavy_lang_names(lib_template(LIB_TGL, &bare)?)?
        }
        // libs/pd/tabread.pd, transcribed with the file's object
        // indices: 0 inlet, 1 outlet, 2 `@hv_obj __tabread $1`, 3 `route set`, 4 text,
        // 5 `@hv_obj system`, 6 `max 0`, 7 `t f b`, 8 `symbol $1`, 9 `min 0`,
        // 10 msg `table $1 length`, 11 `- 1`. Objects 8 -> 10 -> 5 (symbol, the message, system)
        // are ONE length source here (`__tablen`, at 8): a bang from `t`'s right outlet always
        // makes them output `(float) hTable_getLength` of the CREATION-ARG table ($1) at the
        // message's timestamp and nothing else; 5 and 10 are skipped.
        "tabread" => {
            let t =
                Arg::Sym(table_ref(n).ok_or_else(|| cerr::<Diag>(n, "tabread: no table name"))?);
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Obj(HV_TABREAD.to_string(), vec![t.clone()]),
                    os("route", &["set"]),
                    TObj::Skip,
                    TObj::Skip,
                    o("max", &[0.0]),
                    os("t", &["f", "b"]),
                    TObj::Obj(HV_TABLEN.to_string(), vec![t]),
                    o("min", &[0.0]),
                    TObj::Skip,
                    o("-", &[1.0]),
                ],
                &[
                    (0, 0, 3, 0),
                    (2, 0, 1, 0),
                    (3, 0, 2, 1),
                    (3, 1, 7, 0),
                    (6, 0, 9, 0),
                    (7, 0, 6, 0),
                    (7, 1, 8, 0),
                    (8, 0, 11, 0),
                    (9, 0, 2, 0),
                    (11, 0, 9, 1),
                ],
            )
        }
        // libs/pd/tabwrite.pd: 0 inlet (x 12), 1 inlet (x 82), 2 outlet,
        // 3 `@hv_obj __tabwrite $1` (inlets by x: 142 -> 0, 206 -> 1, 257 -> 2), 4 `route set`,
        // 5 text. `__tabwrite` never sends (cTabwrite), so the outlet stays silent.
        "tabwrite" => {
            let t =
                Arg::Sym(table_ref(n).ok_or_else(|| cerr::<Diag>(n, "tabwrite: no table name"))?);
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(OutletIdx::new(0)),
                    TObj::Obj(HV_TABWRITE.to_string(), vec![t]),
                    os("route", &["set"]),
                    TObj::Skip,
                ],
                &[
                    (0, 0, 4, 0),
                    (1, 0, 3, 1),
                    (3, 0, 2, 0),
                    (4, 0, 3, 2),
                    (4, 1, 3, 0),
                ],
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(t))
}

/// A list type that is one of [`LIST_TYPES`] in another case (`list APPEND`).
fn is_list_case_variant(s: &str) -> bool {
    !LIST_TYPES.contains(&s) && LIST_TYPES.contains(&s.to_lowercase().as_str())
}

/// The refusal of a case variant of a list type ([`is_list_case_variant`]), with no code, in the pd modes' words when
/// `pd`: those name no rule, so only hvcc mode's sets `list-function`.
fn list_case_refusal(n: &Node, s: &str, pd: bool) -> Diag {
    let why = if pd {
        format!(
            "`list {s}`: vanilla Pd's list functions are lower case and it has none named `{s}`: it posts \"list \
             {s}: unknown function\" and creates no box (src/x_list.c `list_new`), so pdlang refuses it too"
        )
    } else {
        format!(
            "`list {}`: hvcc upper-cases the list type and compiles it as \
             `list {}`, but Pd's list sub-selectors are lower case and vanilla Pd does not \
             accept `list {}`, so pdlang does not support it",
            s,
            s.to_lowercase(),
            s
        )
    };
    cerr(n, &why)
}

/// A user `until` under `-fcompat=libpd` / `pdlang` on the static loadbang schedule is Pd's object, one
/// [`PD_UNTIL`] primitive between its two inlets and its outlet (`Sim::pd_until` runs its loop). Creation arguments
/// are ignored, as Pd's `until_new` takes none. The run-time queue builds [`pd_until_tmpl`] instead
/// (`queue_libs.rs`), and hvcc mode keeps libs/pd/until.pd ([`expansion`]).
pub(super) fn pd_until_static_tmpl() -> Tmpl {
    tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Obj(PD_UNTIL.to_string(), Vec::new()),
        ],
        &[(0, 0, 3, 0), (1, 0, 3, 1), (3, 0, 2, 0)],
    )
}

/// A user `list fromsymbol` (`from`) or `list tosymbol` under `-fcompat=libpd` / `pdlang`: one [`PD_LIST_FROMSYM`] /
/// [`PD_LIST_TOSYM`] primitive between the object's one inlet and its outlet (Pd's classes have no other). Every
/// path builds it: the static schedule runs it (`Sim::pd_list_fromsymbol` / `Sim::pd_list_tosymbol`), the run-time
/// queue refuses it by name. hvcc mode keeps [`expansion`]'s refusal (hvcc's `__list` has neither type).
pub(super) fn pd_list_sym_tmpl(from: bool) -> Tmpl {
    let prim = if from { PD_LIST_FROMSYM } else { PD_LIST_TOSYM };
    tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Obj(prim.to_string(), Vec::new()),
        ],
        &[(0, 0, 2, 0), (2, 0, 1, 0)],
    )
}

/// libs/pd/int.pd, object for object: `[f]` (the stored value, `arg` its creation argument) into `[t a a]`, whose
/// `[> 0]` picks `[__floor]` (positive) or `[__ceil]` (zero or negative) through `[__if]`. The pd modes expand `int`
/// as [`pd_int_tmpl`] instead.
fn int_tmpl(arg: f64) -> Tmpl {
    let objs = vec![
        TObj::Inlet(0),
        o("f", &[arg]),
        TObj::Inlet(1),
        TObj::Outlet(OutletIdx::new(0)),
        o(HV_IF, &[arg]),
        o(">", &[0.0]),
        o(HV_FLOOR, &[]),
        o(HV_CEIL, &[]),
        TObj::Skip,
        os("t", &["a", "a"]),
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 0, 9, 0),
        (2, 0, 1, 1),
        (4, 0, 7, 0),
        (4, 1, 6, 0),
        (5, 0, 4, 1),
        (6, 0, 3, 0),
        (7, 0, 3, 0),
        (9, 0, 4, 0),
        (9, 1, 5, 0),
    ];
    tmpl(objs, &conns)
}

/// The libpd / pdlang mode `int`: Pd's `pdint_float`, `(t_float)(int64_t)f` (src/x_connective.c:45 at f009fd8d), as
/// libpd as x86-64 builds it (`cvttss2si`): truncation toward zero, +0 for a value in (-1, 0), and the integer
/// indefinite -2^63 for a NaN or a value outside int64's range (C leaves that cast undefined). `[f]` (the stored
/// value, `arg` its creation argument) into `[max -2^63] -> [min 2^63]` (Pd's compare-and-select, `f > k ? f : k`,
/// gives k for a NaN), which clamps it to `c` in [-2^63, 2^63] so that no NaN reaches the arithmetic; then
/// `trunc(c) = floor(c) + (c < 0) * (c != floor(c))` plus the offset `(c < 2^63) * 2^64 - 2^64`, +0 in range and
/// -2^64 at 2^63 (2^63 - 2^64 = -2^63). The sum is `up + (floor(c) + offset)`: IEEE addition in round-to-nearest gives
/// -0 + 0 = +0 (`floor(-0)`, or -1 + 1 for c in (-1, 0)) and leaves every other value as it is; the lowering emits it
/// as a plain `fadd`, which LLVM folds only under `nsz`. There is no `[__if]` (libs/pd/int.pd picks `floor` or `ceil`
/// through one): the run-time queue generates both arms of one with what follows inlined into each, and its timing
/// bound walks every path through them.
fn pd_int_tmpl(arg: f64) -> Tmpl {
    const LIM: f64 = 9_223_372_036_854_775_808.0;
    let objs = vec![
        TObj::Inlet(0),
        o("f", &[arg]),
        TObj::Inlet(1),
        TObj::Outlet(OutletIdx::new(0)),
        o("max", &[-LIM]),
        o("min", &[LIM]),
        os("t", &["a", "a", "a", "a"]),
        o("<", &[LIM]),
        o("*", &[2.0 * LIM]),
        o("-", &[2.0 * LIM]),
        o("+", &[0.0]),
        o("<", &[0.0]),
        o("*", &[0.0]),
        o(HV_FLOOR, &[]),
        os("t", &["a", "a"]),
        o("!=", &[0.0]),
        o("+", &[0.0]),
    ];
    let conns = [
        (0, 0, 1, 0),
        (2, 0, 1, 1),
        (1, 0, 4, 0),
        (4, 0, 5, 0),
        (5, 0, 6, 0),
        // the offset into `[+ 0]` (10)'s right inlet
        (6, 3, 7, 0),
        (7, 0, 8, 0),
        (8, 0, 9, 0),
        (9, 0, 10, 1),
        // c < 0 into `[* 0]` (12)'s right inlet
        (6, 2, 11, 0),
        (11, 0, 12, 1),
        // floor(c) into `[!= 0]` (15)'s right inlet, and floor(c) + offset into `[+ 0]` (16)'s
        (6, 1, 13, 0),
        (13, 0, 14, 0),
        (14, 1, 15, 1),
        (14, 0, 10, 0),
        (10, 0, 16, 1),
        // (c != floor(c)) * (c < 0) + (floor(c) + offset) to the outlet
        (6, 0, 15, 0),
        (15, 0, 12, 0),
        (12, 0, 16, 0),
        (16, 0, 3, 0),
    ];
    tmpl(objs, &conns)
}

/// A user `random` under `-fcompat=libpd` / `pdlang` is Pd's object, one
/// [`PD_RANDOM`] primitive between its two inlets and its outlet (every path: the static and timed expansion and
/// the run-time queue's). Pd's creation arg is `A_DEFFLOAT` (`x_misc.c:93-94`): none is 0, extra args are ignored
/// (`pd_typedmess`, `m_class.c:1094-1124`), a symbol is "bad arguments" (the object is not created: refused).
pub(super) fn pd_random_tmpl(n: &Node) -> Result<Tmpl, Diag> {
    let f = match n.args.first() {
        None => 0.0,
        Some(Arg::Num(x)) if x.is_finite() => *x,
        Some(_) => {
            return Err(cerr::<Diag>(
                n,
                "`random` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)",
            ).code(Code::BadArgument))
        }
    };
    Ok(tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Obj(PD_RANDOM.to_string(), vec![Arg::Num(f)]),
        ],
        &[(0, 0, 3, 0), (1, 0, 3, 1), (3, 0, 2, 0)],
    ))
}

/// libs/pd/list.pd's graph: inlet 0 and 1 into one `__list` node whose outlets 0 / 1 / 2 are the object's. `args` are
/// the node's arguments: the type, then (in the pd modes only: `expansion_mode`) the creation atoms.
fn list_tmpl(args: Vec<Arg>) -> Tmpl {
    tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Inlet(1),
            TObj::Obj(HV_LIST.to_string(), args),
            TObj::Outlet(OutletIdx::new(1)),
            TObj::Outlet(OutletIdx::new(2)),
            TObj::Skip,
        ],
        &[
            (0, 0, 3, 0),
            (2, 0, 3, 1),
            (3, 0, 1, 0),
            (3, 1, 4, 0),
            (3, 2, 5, 0),
        ],
    )
}

/// A pd-mode `unpack`: hvcc's template (a `__slice i 1` per outlet, the last first) with the slot's creation word
/// as each slice's third argument (`f` for a number), which marks the slice as `unpack`'s and gives the simulation
/// Pd's slot type (`sim::pd_unpack_slot`; `unpack_new` / `unpack_list` in src/x_connective.c). The run-time queue
/// reads only the first two. `None` for a bare `unpack` (hvcc mode's refusal; the pd modes write Pd's `0 0` first).
fn pd_unpack_typed_tmpl(n: &Node) -> Option<Tmpl> {
    if n.args.is_empty() {
        return None;
    }
    let word = |a: &Arg| match a {
        Arg::Sym(s) => s.clone(),
        Arg::Num(_) => "f".to_string(),
    };
    let mut objs = vec![TObj::Inlet(0)];
    let mut conns = Vec::new();
    for i in (0..n.args.len()).rev() {
        let x = objs.len();
        let args = vec![
            Arg::Num(i as f64),
            Arg::Num(1.0),
            Arg::Sym(word(&n.args[i])),
        ];
        objs.push(TObj::Obj(HV_SLICE.to_string(), args));
        objs.push(TObj::Outlet(OutletIdx::new(i)));
        conns.push((0, 0, x, 0));
        conns.push((x, 0, x + 1, 0));
    }
    Some(Tmpl { objs, conns })
}

/// PdSelectObject.to_hv / PdRouteObject.to_hv: inlet -> __switchcase; case i -> `__cast_b` (select) or `slice 1 -1`
/// (both slice outlets, route) -> outlet i; the default outlet N -> outlet N; an unconnected right inlet (hvcc: "The
/// right inlet of select/route is not supported. It will not do anything."). `unique`: refuse two cases of one hash,
/// as hvcc does; the pd modes accept them, Pd's `select` / `route` taking the first case that matches (the later
/// one's outlet never fires).
fn sel_route_tmpl(n: &Node, unique: bool) -> Result<Tmpl, Diag> {
    // On the compile path a box with no argument reaches here in hvcc mode only: the pd modes' front end
    // writes in Pd's `0` first (`desugar::PD_BARE_CONTROL`).
    if n.args.is_empty() {
        return Err(cerr::<Diag>(
            n,
            &format!(
                "`{}` needs at least one argument (hvcc: \"At least one argument is \
                 required.\")",
                n.name
            ),
        )
        .code(Code::BadArgument));
    }
    let mut seen = HashSet::new();
    for a in &n.args {
        if !seen.insert(case_hash(n, a)?) && unique {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`{}` has two cases with the same hash (hvcc: \"All arguments ... must \
                     be unique\", or a duplicate C `case` label)",
                    n.name
                ),
            )
            .code(Code::SymbolValue));
        }
    }
    let route = n.name == "route";
    let k = n.args.len();
    let mut objs = vec![
        TObj::Inlet(0),
        TObj::Inlet(1),
        TObj::Obj(HV_SWITCH.to_string(), n.args.clone()),
        TObj::Outlet(OutletIdx::new(k)),
    ];
    if route {
        // the switchcase knows it is a route (the `float` special case)
        objs[2] = TObj::Obj(format!("{} route", HV_SWITCH), n.args.clone());
    }
    let mut conns = vec![(0, 0, 2, 0), (2, k, 3, 0)];
    // hvcc warns ("The right inlet of select is not supported. It will not do
    // anything.") and the message goes nowhere: a sink stands for it.
    objs.push(o(HV_UNUSED_INLET, &[]));
    conns.push((1, 0, objs.len() - 1, 0));
    for i in 0..k {
        let x = objs.len();
        if route {
            objs.push(o(HV_SLICE, &[1.0, -1.0]));
        } else {
            objs.push(o(HV_CAST_B, &[]));
        }
        objs.push(TObj::Outlet(OutletIdx::new(i)));
        conns.push((2, i, x, 0));
        conns.push((x, 0, x + 1, 0));
        if route {
            conns.push((x, 1, x + 1, 0));
        }
    }
    Ok(Tmpl { objs, conns })
}

/// The expansion of a value object on a patch of mode `pd` (`Patch::compat.follows_pd()`):
/// Pd's `random` there, [`expansion`] otherwise.
pub(super) fn expansion_mode(n: &Node, has_input: bool, pd: bool) -> Result<Option<Tmpl>, Diag> {
    if pd && n.kind == NodeKind::Object && n.name == "until" {
        return Ok(Some(pd_until_static_tmpl()));
    }
    if pd && n.kind == NodeKind::Object && n.name == "random" {
        return pd_random_tmpl(n).map(Some);
    }
    if pd && n.kind == NodeKind::Object && matches!(n.name.as_str(), "sel" | "select" | "route") {
        return sel_route_tmpl(n, false).map(Some);
    }
    if pd && n.kind == NodeKind::Object && n.name == "int" {
        return Ok(Some(pd_int_tmpl(abs_args(n, &[0.0], pd)?[0])));
    }
    // Pd's `symbol` (a cell holding a symbol, `pdsymbol_new`) and a `pack` with a symbol slot (`pack_new`), the
    // run-time queue's expansions; the simulation runs them as Pd does (`Sim::pd_symbol`, `Sim::pd_pack`).
    if pd && n.kind == NodeKind::Object && n.name == "symbol" {
        return super::pd_symbol_tmpl(n).map(Some);
    }
    if pd && n.kind == NodeKind::Object && super::symvals::pd_pack_has_sym(n) {
        return super::symvals::pd_pack_tmpl(n).map(Some);
    }
    // A float-only pd-mode `pack` reads each symbol argument as Pd does: a float slot holding 0, a pointer slot
    // refused.
    if pd && n.kind == NodeKind::Object && n.name == "pack" {
        if let Some(x) = super::symvals::pd_pack_float_words(n)? {
            return expansion_in(&x, has_input, pd);
        }
    }
    if pd && n.kind == NodeKind::Object && n.name == "unpack" {
        if let Some(t) = pd_unpack_typed_tmpl(n) {
            return Ok(Some(t));
        }
    }
    // `list prepend <atoms>` in the pd modes: Pd's `list_prepend_new` (x_list.c) stores the creation atoms as the
    // initial list, so they ride on the `__list` node after its type (hvcc's template would drop them). So do the
    // atoms (floats and symbols) of `list append <atoms>` (`list_append_new`), of `list store <atoms>`
    // (`list_store_new`: the stored list a bang outputs and a list is prepended to), and of `[list <float> <atoms>...]`
    // (`list_new`: `list append` with every atom when the first is not a symbol), and `list split`'s split point
    // (`list_new`: `atom_getfloatarg(1, ...)`, 0 for a symbol, the further atoms ignored; `list_split_new`'s `x_f`,
    // element 0 of the node's stored list).
    if pd && n.kind == NodeKind::Object && n.name == "list" {
        match n.args.as_slice() {
            // `list fromsymbol` / `list tosymbol`: Pd's objects (src/x_list.c), each one primitive; `list_new`
            // ignores any further atom.
            [Arg::Sym(s), ..] if s == "fromsymbol" || s == "tosymbol" => {
                return Ok(Some(pd_list_sym_tmpl(s == "fromsymbol")))
            }
            [Arg::Sym(s), _, ..] if s == "prepend" || s == "append" || s == "store" => {
                return Ok(Some(list_tmpl(n.args.clone())))
            }
            [Arg::Sym(s), a, ..] if s == "split" => {
                let f = match a {
                    Arg::Num(v) => *v,
                    Arg::Sym(_) => 0.0,
                };
                return Ok(Some(list_tmpl(vec![Arg::Sym(s.clone()), Arg::Num(f)])));
            }
            // `list_trim_new` / `list_length_new` take no argument: `list_new` ignores the rest.
            [Arg::Sym(s), _, ..] if s == "trim" || s == "length" => {
                return Ok(Some(list_tmpl(vec![Arg::Sym(s.clone())])))
            }
            [Arg::Sym(s), ..] if is_list_case_variant(s) => {
                return Err(list_case_refusal(n, s, pd))
            }
            [Arg::Num(_), ..] => {
                let mut args = vec![Arg::Sym("append".to_string())];
                args.extend(n.args.iter().cloned());
                return Ok(Some(list_tmpl(args)));
            }
            _ => {}
        }
    }
    if pd && n.kind == NodeKind::Object {
        if let Some(prim) = pd_acoustic_prim(&n.name) {
            return Ok(Some(pd_acoustic_tmpl(prim)));
        }
        // Pd's tgl nonzero, stripnote's list velocity, clip_float.
        match n.name.as_str() {
            "tgl" if has_input => return Ok(Some(pd_tgl_tmpl(pd_tgl_nonzero(n)))),
            "stripnote" => {
                abs_args(n, &[], pd)?;
                return heavy_lang_names(lib_template(PD_STRIPNOTE, n)?).map(Some);
            }
            "clip" => return pd_clip_tmpl(n).map(Some),
            _ => {}
        }
    }
    expansion_in(n, has_input, pd)
}

/// A libpd / pdlang-mode `until` on the run-time queue: Pd's object (`x_connective.c` `until_bang` / `until_float` /
/// `until_bang2`), not hvcc's libs/pd/until.pd. A float sets `x_run` and the count (negative -> 0, truncated to int);
/// a bang sets the count to -1 (it runs until stopped); then, while `x_run` and the count is nonzero, the count is
/// decremented and the outlet banged. A bang into the right inlet clears `x_run`. Creation arguments are ignored, as
/// Pd's `until_new` takes none. The loop re-enters `[spigot]` (x_run) with a bang, so the queue builds it as one
/// run-time loop whose trip count is the count cell ([`QStmt::Loop`]), not an unrolled chain.
///
/// Objects: 0 inlet, 1 `[route bang]`, 2 `[-1(`, 3 `[max 0]`, 4 `[i]`, 5 `[t b f]` (the count first, then start),
/// 6 `[t b b]` (x_run = 1, then the loop), 7 `[f]` (the count), 8 `[1(`, 9 `[spigot]` (x_run), 10 `[sel 0]`
/// (the count is zero: stop), 11 `[t b b f]` (count - 1, the outlet, the next round), 12 `[- 1]`, 13 outlet,
/// 14 inlet (right), 15 `[0(`.
pub(super) fn pd_until_tmpl() -> Tmpl {
    tmpl(
        vec![
            TObj::Inlet(0),                  // 0
            os("route", &["bang"]),          // 1
            m("-1"),                         // 2
            o("max", &[0.0]),                // 3
            o("i", &[]),                     // 4
            os("t", &["b", "f"]),            // 5
            os("t", &["b", "b"]),            // 6
            o("f", &[]),                     // 7
            m("1"),                          // 8
            o("spigot", &[]),                // 9
            o("sel", &[0.0]),                // 10
            os("t", &["b", "b", "f"]),       // 11
            o("-", &[1.0]),                  // 12
            TObj::Outlet(OutletIdx::new(0)), // 13
            TObj::Inlet(1),                  // 14
            m("0"),                          // 15
        ],
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (1, 1, 3, 0),
            (2, 0, 5, 0),
            (3, 0, 4, 0),
            (4, 0, 5, 0),
            (5, 1, 7, 1),
            (5, 0, 6, 0),
            (6, 1, 8, 0),
            (8, 0, 9, 1),
            (6, 0, 9, 0),
            (9, 0, 7, 0),
            (7, 0, 10, 0),
            (10, 1, 11, 0),
            (11, 2, 12, 0),
            (12, 0, 7, 1),
            (11, 1, 13, 0),
            (11, 0, 9, 0),
            (14, 0, 15, 0),
            (15, 0, 9, 1),
        ],
    )
}

#[cfg(test)]
#[path = "pdctlfix_tests.rs"]
mod pdctlfix_tests;

#[cfg(test)]
#[path = "listprep_cl0_tests.rs"]
mod listprep_cl0_tests;

#[cfg(test)]
#[path = "pduntil_static_tests.rs"]
mod pduntil_static_tests;

#[cfg(test)]
#[path = "pdint_tests.rs"]
mod pdint_tests;

/// Pd's `x_nonzero` of a tgl record (`toggle_new`, libpd.a g_toggle.o): arg 14 when the record has exactly 14
/// args and it is a
/// float, else 1; a 0 (or NaN) nonzero becomes 1.
pub(super) fn pd_tgl_nonzero(n: &Node) -> f32 {
    match (n.args.len(), n.args.get(13)) {
        (14, Some(Arg::Num(v))) if (*v as f32) != 0.0 && !v.is_nan() => *v as f32,
        _ => 1.0,
    }
}

/// A fed tgl under `-fcompat=libpd` / `pdlang` is Pd's `toggle_bang` /
/// `toggle_float` (g_toggle.o): a float sets `x_on` and is sent; a bang sets `x_on` to `x_nonzero` when `x_on` is 0
/// or NaN (`comiss` unordered falls through), else to +0, and sends it. Objects: 0 inlet, 1 outlet,
/// 2 `__switchcase bang`, 3 `[f 0]` (x_on, 0 at creation: an init-on tgl is lowered by `lower_iemgui_init` before
/// this), 4 `[abs]`, 5 `[> 0]` (1 = x_on is nonzero and not NaN), 6 `[sel 1 0]`, 7 `[f 0]`, 8 `[f nz]`,
/// 9 `[t f f]` (x_on is set first, then sent, as toggle_float does).
fn pd_tgl_tmpl(nz: f32) -> Tmpl {
    tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Outlet(OutletIdx::new(0)),
            os(HV_SWITCH, &["bang"]),
            o("f", &[0.0]),
            o("abs", &[]),
            o(">", &[0.0]),
            o("sel", &[1.0, 0.0]),
            o("f", &[0.0]),
            o("f", &[nz as f64]),
            os("t", &["f", "f"]),
        ],
        &[
            (0, 0, 2, 0),
            (2, 0, 3, 0),
            (2, 1, 9, 0),
            (3, 0, 4, 0),
            (4, 0, 5, 0),
            (5, 0, 6, 0),
            (6, 0, 7, 0),
            (6, 1, 8, 0),
            (7, 0, 9, 0),
            (8, 0, 9, 0),
            (9, 1, 3, 1),
            (9, 0, 1, 0),
        ],
    )
}

/// A user `clip` under `-fcompat=libpd` / `pdlang` is Pd's (x_arithmetic.o
/// `clip_new` / `clip_float` / `clip_bang`): two
/// `A_DEFFLOAT` args (lo, hi; a missing one is 0, extra ones are ignored, a symbol is "bad arguments"), passive
/// float inlets for lo / hi, a float is stored and sent as `lo > f ? lo : minss(hi, f)` (= `hi < f ? hi : f`, a NaN
/// passes), a bang sends the stored float the same way, and a list is distributed over the three inlets
/// (`obj_list`, right to left). Objects: 0-2 inlets, 3 outlet, 4 `__switchcase bang`, 5 `[f 0]` (the stored f),
/// 6 `[unpack f f f]` (a list's lo / hi first; a float only leaves outlet 0), 7 `[t f f f]`, 8 `[min]` (pd-mode
/// min's float entry is `f1 < f2 ? f1 : f2`, a NaN gives f2: `hi < f ? hi : f` needs hi as its left operand and f
/// stored in its right inlet), 9 `[f 0]` (min's result), 10 `[< lo]` (`f < lo` = `lo > f`, both false on NaN),
/// 11 `[sel 1 0]`, 12 `[f lo]`, 13 `[t b f]` (f into min's right inlet, then a bang), 14 `[f hi]` (hi into min's left).
fn pd_clip_tmpl(n: &Node) -> Result<Tmpl, Diag> {
    let mut a = [0.0f64; 2];
    for (i, x) in n.args.iter().take(2).enumerate() {
        match x {
            Arg::Num(v) => a[i] = *v,
            Arg::Sym(_) => {
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "`clip` creation arg {} is not a number: vanilla Pd does not create the object (bad \
                         arguments)",
                        i + 1
                    ),
                ).code(Code::BadArgument))
            }
        }
    }
    Ok(tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Inlet(2),
            TObj::Outlet(OutletIdx::new(0)),
            os(HV_SWITCH, &["bang"]),
            o("f", &[0.0]),
            os("unpack", &["f", "f", "f"]),
            os("t", &["f", "f", "f"]),
            o("min", &[]),
            o("f", &[0.0]),
            o("<", &[a[0]]),
            o("sel", &[1.0, 0.0]),
            o("f", &[a[0]]),
            os("t", &["b", "f"]),
            o("f", &[a[1]]),
        ],
        &[
            (0, 0, 4, 0),
            (4, 0, 5, 0),
            (4, 1, 6, 0),
            (6, 2, 14, 1),
            (6, 1, 10, 1),
            (6, 1, 12, 1),
            (6, 0, 7, 0),
            (5, 0, 7, 0),
            (7, 2, 5, 1),
            (7, 1, 13, 0),
            (13, 1, 8, 1),
            (13, 0, 14, 0),
            (14, 0, 8, 0),
            (8, 0, 9, 1),
            (7, 0, 10, 0),
            (10, 0, 11, 0),
            (11, 0, 12, 0),
            (11, 1, 9, 0),
            (12, 0, 3, 0),
            (9, 0, 3, 0),
            (1, 0, 10, 1),
            (1, 0, 12, 1),
            (2, 0, 14, 1),
        ],
    ))
}

/// The primitive of a Pd x_acoustics class (`mtof` ...) in libpd / pdlang mode.
pub(super) fn pd_acoustic_prim(name: &str) -> Option<&'static str> {
    Some(match name {
        "mtof" => PD_MTOF,
        "ftom" => PD_FTOM,
        "dbtopow" => PD_DBTOPOW,
        "dbtorms" => PD_DBTORMS,
        "powtodb" => PD_POWTODB,
        "rmstodb" => PD_RMSTODB,
        _ => return None,
    })
}

/// A user `mtof` / `ftom` / `dbtopow` / `dbtorms` / `powtodb` / `rmstodb` under
/// `-fcompat=libpd` / `pdlang` is Pd's object (x_acoustics.c): one inlet, a float method only
/// (`class_addfloat`), one outlet; the one unop primitive between them (every path: static, timed and the
/// run-time queue's). Pd's `class_new` declares no creation args, so extra args are ignored (`pd_typedmess`).
fn pd_acoustic_tmpl(prim: &str) -> Tmpl {
    tmpl(
        vec![
            TObj::Inlet(0),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Obj(prim.to_string(), vec![]),
        ],
        &[(0, 0, 2, 0), (2, 0, 1, 0)],
    )
}

/// The libs/pd abstractions the static / timed paths expand from their
/// verbatim text, with their `@hv_arg` defaults (the creation-arg check).
fn static_lib(name: &str) -> Option<(&'static str, &'static [f64])> {
    Some(match name {
        // no `@hv_arg`
        "stripnote" => (LIB_STRIPNOTE, &[]),
        // `@hv_arg \$1 range float 2 false`
        "random" => (LIB_RANDOM, &[2.0]),
        // `@hv_arg \$1 velocity float 0 false`, `@hv_arg \$2 duration float 0 false`
        "makenote" => (LIB_MAKENOTE, &[0.0, 0.0]),
        _ => return None,
    })
}

/// A `pd @hv_obj <t>` sub-canvas names a HeavyLang object (hv2ir reduces
/// it to an IR object): `floor` -> `__floor` (HLangUnop), `slice` -> `__slice`
/// (HLangSlice), `random` -> `__random` (HLangRandom.reduce). IR names (`__...`)
/// are kept as they are.
fn heavy_lang_names(mut t: Tmpl) -> Result<Tmpl, Diag> {
    for ob in t.objs.iter_mut() {
        if let TObj::Obj(name, _) = ob {
            match name.as_str() {
                "@hv floor" => *name = HV_FLOOR.to_string(),
                "@hv slice" => *name = HV_SLICE.to_string(),
                "@hv random" => *name = HV_RANDOM.to_string(),
                _ => {}
            }
        }
    }
    Ok(t)
}

/// A `tgl` record `tgl size init send receive label ...`: pd2hv reads the
/// send / receive names at args 2 / 3 (PdParser.py `arg_index` "tgl": (2, 3)) and
/// treats only the literal `empty` as "no name".
pub(super) fn tgl_names_empty(n: &Node) -> bool {
    let name = |i: usize| matches!(n.args.get(i), Some(Arg::Sym(s)) if s == "empty");
    name(2) && name(3)
}

/// A GUI object lowered through its libs/pd abstraction: a `bng`
/// or a `tgl` with an input and no send / receive name.
pub(super) fn is_fed_gui_lib(n: &Node, has_input: bool) -> bool {
    n.kind == NodeKind::Object
        && has_input
        && match n.name.as_str() {
            "bng" => bng_names_empty(n),
            "tgl" => tgl_names_empty(n),
            _ => false,
        }
}

#[cfg(test)]
mod ctlfid_tests;
