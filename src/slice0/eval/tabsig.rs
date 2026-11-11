//! Cycle 146 (w2-tabsig, GOALS D5 step 2b, B-OP7): vanilla Pd 0.56-5's `tabread~` and `tabread4~` reading a
//! READ-ONLY table, in libpd and pdlang mode (no pdlang-mode deviation: both pd modes are exact). hvcc mode keeps its
//! refusal (hvcc's `tabread4~` differs; a later hvcc-parity task).
//!
//! Source: `src/d_array.c` at pure-data f009fd8d; the kernels as the image's `-ffast-math` `/opt/libpd/lib/libpd.a`
//! compiles them (`harness/evidence/tabsig-cycle146/perform.dis`, constants in `rodata.txt`):
//!
//! * `tabread~` (one signal inlet, the index): `int index = *in` (`cvttss2si`: NaN and every value outside the int
//!   range give INT_MIN), `index < 0 -> 0`, `index > n - 1 -> n - 1`, `out = buf[index]`.
//! * `tabread4~` (signal inlets: the index and the onset): `findex = (double)in + (double)onset`, `index = (int)findex`
//!   (`cvttsd2si`, INT_MIN outside the range), `n - 3 < 1` (a table of fewer than 4 points) -> 0; `index < 1 -> 1,
//!   frac = 0`; `index > n - 3 -> n - 3, frac = 1`; else `frac = (float)(findex - index)`. Then, in f32 and in the order
//!   gcc's fast-math reassociation emits (perform.dis 0xb4d-0xbae; 3.0 = .LC6, 1/6 = .LC4 0x3e2aaaab, 1.0 = .LC5):
//!   `cmb = c - b; t = (cmb * 3 + (a - d)) * frac - (a + a) + (b * 3 - d); out = (t * ((1 - frac) * (1/6)) + cmb) * frac
//!   + b` with `a b c d = buf[index - 1 .. index + 2]`.
//!
//! A read-only table's contents are compile-time constants, so a reader indexes a private constant global holding the
//! table as Pd sizes it (`pd_table`); nothing at run time reads or writes the ctx table slots (docs/STATE-ABI.md 4s).
//! Pd's sizes: an `#X array NAME SIZE` is `(int)SIZE` points (100 when that is <= 0, g_array.c `graph_array`), its `#A`
//! values from point 0, the rest 0 and any surplus dropped (`garray_list`); a `table NAME SIZE` is `(int)SIZE` zeros (100
//! when < 1 or absent, x_array.c `table_donew`). A value atom is read as Pd's binbuf does (decimal -> double -> float).

use super::*;
use crate::pdparse::{Arg, NodeKind};
use std::rc::Rc;

/// A table reader's compile-time part: which object, the table's name and its contents as Pd sizes them.
#[derive(Clone)]
pub(in crate::slice0) struct TabSig {
    /// `tabread4~` (4-point interpolation, two signal inlets) or `tabread~`.
    pub(in crate::slice0) interp: bool,
    /// The table's name (the constant global's name is derived from it).
    pub(in crate::slice0) name: String,
    /// The table's points, as Pd holds them after loading the patch.
    pub(in crate::slice0) data: Rc<[f32]>,
}

/// The diagnostic prefix of every pd-mode signal-table refusal.
pub(in crate::slice0) const TABSIG_REFUSAL: &str =
    "pdlang lowers `tabread~` / `tabread4~` in libpd and pdlang mode only over a read-only table";

/// The classes that write a table at run time (or at load, `soundfiler`) or that set a table name at run time.
const TABLE_WRITERS: &[&str] = &["tabwrite", "tabwrite~", "tabsend~", "soundfiler", "array"];

/// Classes that send messages named at run time (a `qlist` / `textfile` line `NAME ...` addresses any receiver).
const RUNTIME_SENDERS: &[&str] = &["qlist", "textfile"];

fn refuse(src: &pdparse::Node, why: &str) -> String {
    format!(
        "`{}` (node {}): {}: {}",
        src.name, src.index, TABSIG_REFUSAL, why
    )
}

/// Pd's `atom_getfloat` of a binbuf atom: the decimal read as a double (`strtod`), then stored as a t_float.
fn pd_atom_f32(text: &str) -> Option<f32> {
    let v: f64 = text.parse().ok()?;
    let f = v as f32;
    f.is_finite().then_some(f)
}

/// Pd's `int n = fsize` of a t_float size, `None` outside the int range.
fn pd_int(f: f32) -> Option<i64> {
    if !(f > -2147483649.0 && f < 2147483648.0) {
        return None;
    }
    Some(f.trunc() as i64)
}

/// Resolve the table `reader` (a pd-mode `tabread~` / `tabread4~`) reads, as Pd sizes and fills it, or refuse with the
/// reason the table is not read-only or not sized exactly as Pd does.
pub(in crate::slice0) fn pd_table(
    patch: &Patch,
    reader: &pdparse::Node,
) -> Result<Rc<[f32]>, String> {
    let name = match reader.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
        [] => {
            return Err(refuse(
                reader,
                "it names no table (Pd outputs zeros and reports no such array)",
            ))
        }
        [_] => {
            return Err(refuse(
                reader,
                "its argument is not a table name (Pd: \"expected symbolic array name\")",
            ))
        }
        _ => {
            return Err(refuse(
                reader,
                "it names more than one table (a multichannel reader is not lowered)",
            ))
        }
    };
    // A message into the reader (`set`, or a float into its main signal inlet) is not lowered.
    let control_out = |s: &pdparse::Node| {
        !(s.kind == NodeKind::Object && s.name.ends_with('~'))
            || matches!(
                s.name.as_str(),
                "snapshot~" | "env~" | "threshold~" | "bang~" | "sig2float~"
            )
    };
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == reader.index && patch.node(e.src_node).map(control_out).unwrap_or(true)
    }) {
        return Err(refuse(
            reader,
            &format!(
                "a message reaches its inlet {} from node {} (a `set` or a float into it is not lowered)",
                e.dst_inlet, e.src_node
            ),
        ));
    }
    let n_in = if reader.name == "tabread4~" { 2 } else { 1 };
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == reader.index && e.dst_inlet >= n_in)
            || (e.src_node == reader.index && e.src_outlet > 0)
    }) {
        return Err(refuse(
            reader,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (Pd's {} has {} inlet(s) \
                 and one outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet, reader.name, n_in
            ),
        ));
    }
    let writes = writer_of(patch, &name);
    if let Some((n, why)) = writes {
        return Err(refuse(
            reader,
            &format!("table `{}`: {} (node {})", name, why, n),
        ));
    }
    let mut found: Vec<Vec<f32>> = Vec::new();
    for a in &patch.arrays {
        if a.name != name {
            if a.name.split(' ').next() == Some(name.as_str()) {
                return Err(refuse(
                    reader,
                    &format!(
                        "table `{}`: an `#X array` name with a space is not lowered",
                        name
                    ),
                ));
            }
            continue;
        }
        let size = pd_atom_f32(&a.size).and_then(pd_int).ok_or_else(|| {
            refuse(
                reader,
                &format!(
                    "table `{}`: the `#X array` size `{}` is not a number Pd sizes",
                    name, a.size
                ),
            )
        })?;
        let n = if size <= 0 { 100 } else { size } as u64;
        if n > crate::control::MAX_TABLE_LEN {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}`: {} points is more than the {} pdlang lowers",
                    name,
                    n,
                    crate::control::MAX_TABLE_LEN
                ),
            ));
        }
        let mut v = Vec::with_capacity(n as usize);
        for t in a.values.iter().take(n as usize) {
            v.push(pd_atom_f32(t).ok_or_else(|| {
                refuse(
                    reader,
                    &format!(
                        "table `{}`: the `#A` value `{}` is not a finite number",
                        name, t
                    ),
                )
            })?);
        }
        v.resize(n as usize, 0.0);
        found.push(v);
    }
    for t in &patch.nodes {
        if t.kind != NodeKind::Object || t.name != "table" {
            continue;
        }
        if !matches!(t.args.first(), Some(Arg::Sym(s)) if *s == name) {
            continue;
        }
        let size =
            match t.args.get(1..) {
                Some([]) | None => 0,
                Some([Arg::Num(f)]) => pd_int(*f as f32).ok_or_else(|| {
                    refuse(
                        reader,
                        &format!(
                            "table `{}`: the `table` size {} is outside Pd's int range",
                            name, f
                        ),
                    )
                })?,
                Some(_) => return Err(refuse(
                    reader,
                    &format!(
                        "table `{}`: `table` takes NAME [SIZE] (other arguments are not lowered)",
                        name
                    ),
                )),
            };
        let n = if size < 1 { 100 } else { size } as u64;
        if n > crate::control::MAX_TABLE_LEN {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}`: {} points is more than the {} pdlang lowers",
                    name,
                    n,
                    crate::control::MAX_TABLE_LEN
                ),
            ));
        }
        found.push(vec![0.0; n as usize]);
    }
    let data = match found.len() {
        1 => found.pop().unwrap_or_default(),
        0 => {
            return Err(refuse(
                reader,
                &format!(
                    "no `#X array` or `table` named `{}` in the patch (Pd: \"no such array\"; an abstraction's or a \
                     run-time table is not lowered)",
                    name
                ),
            ))
        }
        k => {
            return Err(refuse(
                reader,
                &format!(
                    "{} tables are named `{}` (Pd warns \"multiply defined\" and which one a reader finds is not modelled)",
                    k, name
                ),
            ))
        }
    };
    // The control layer folds a control `tabread` of a table at compile time with hvcc's table (prims.rs
    // `table_defs`); where that is not Pd's table both cannot be right at once.
    let ctl_reads = patch.nodes.iter().any(|n| {
        n.kind == NodeKind::Object
            && n.name == "tabread"
            && matches!(n.args.first(), Some(Arg::Sym(s)) if *s == name)
    });
    if ctl_reads {
        let same = crate::control::table_defs(patch)
            .ok()
            .and_then(|d| d.into_iter().find(|d| d.name == name))
            .map(|d| {
                d.init.len() == data.len()
                    && d.init
                        .iter()
                        .zip(data.iter())
                        .all(|(a, b)| a.to_bits() == b.to_bits())
            })
            .unwrap_or(false);
        if !same {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}` is also read by a control `tabread`, which pdlang reads with hvcc's table contents, \
                     and Pd's differ",
                    name
                ),
            ));
        }
    }
    Ok(data.into())
}

/// The first object of `patch` that may write the table `name` at run time (or at load), with the reason.
fn writer_of(patch: &Patch, name: &str) -> Option<(usize, String)> {
    let names_it = |n: &pdparse::Node| n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
    let has_set_msg = patch.nodes.iter().any(|n| {
        n.kind == NodeKind::Placeholder && n.name == "msg" && n.body.iter().any(|t| t == "set")
    });
    for n in &patch.nodes {
        match n.kind {
            NodeKind::Object if TABLE_WRITERS.contains(&n.name.as_str()) => {
                if names_it(n) {
                    return Some((n.index, format!("`{}` writes it", n.name)));
                }
                if !n.args.iter().any(|a| matches!(a, Arg::Sym(_))) && n.name != "soundfiler" {
                    return Some((n.index, format!("`{}` names its table at run time", n.name)));
                }
                if n.name == "soundfiler" {
                    return Some((
                        n.index,
                        "`soundfiler` may load it (its table is named by a message)".into(),
                    ));
                }
                if has_set_msg {
                    return Some((
                        n.index,
                        format!("a `set` message box may point `{}` at it", n.name),
                    ));
                }
            }
            NodeKind::Object if RUNTIME_SENDERS.contains(&n.name.as_str()) => {
                return Some((
                    n.index,
                    format!("`{}` sends messages named at run time", n.name),
                ));
            }
            NodeKind::Object if matches!(n.name.as_str(), "s" | "send") => {
                if matches!(n.args.first(), Some(Arg::Sym(s)) if s == name) {
                    return Some((n.index, format!("`{}` sends a message to it", n.name)));
                }
                if n.args.is_empty()
                    || patch
                        .edges
                        .iter()
                        .any(|e| e.dst_node == n.index && e.dst_inlet == 1)
                {
                    return Some((
                        n.index,
                        format!("`{}` names its receiver at run time", n.name),
                    ));
                }
            }
            NodeKind::Placeholder if n.name == "msg" => {
                let mut after_semi = false;
                for t in &n.body {
                    let w = t.trim_end_matches(['\\', ',', ';']);
                    if w == name {
                        return Some((n.index, "a message box names it".into()));
                    }
                    if after_semi && t.contains('$') {
                        return Some((
                            n.index,
                            "a message box sends to a receiver named at run time".into(),
                        ));
                    }
                    after_semi = t.ends_with(';');
                }
            }
            _ => {}
        }
    }
    None
}

/// The private constant global holding `t`'s points (one per table, shared by its readers).
fn table_global<'ctx>(
    module: &Module<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    t: &TabSig,
) -> PointerValue<'ctx> {
    let gname = format!(
        "pdlang_tabsig.{}",
        t.name
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b == b'_' {
                (b as char).to_string()
            } else {
                format!("${:02x}", b)
            })
            .collect::<String>()
    );
    if let Some(g) = module.get_global(&gname) {
        return g.as_pointer_value();
    }
    let vals: Vec<FloatValue> = t.data.iter().map(|v| f32t.const_float(*v as f64)).collect();
    let g = module.add_global(f32t.array_type(t.data.len() as u32), None, &gname);
    g.set_linkage(Linkage::Private);
    g.set_constant(true);
    g.set_initializer(&f32t.const_array(&vals));
    g.set_alignment(4);
    g.as_pointer_value()
}

/// x86's `cvtts?2si` of `x` (an f32 or f64): the truncated value inside the int range, INT_MIN for NaN and outside it.
/// The image's libpd.a is the reference on every target, so the same answer is emitted for ARM and wasm too.
fn cvtt_i32<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    lo: f64,
    nm: &str,
) -> IntValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let ft = x.get_type();
    let ge = builder
        .build_float_compare(F::OGT, x, ft.const_float(lo), &format!("{}_ge", nm))
        .unwrap();
    let lt = builder
        .build_float_compare(
            F::OLT,
            x,
            ft.const_float(2147483648.0),
            &format!("{}_lt", nm),
        )
        .unwrap();
    let ok = builder.build_and(ge, lt, &format!("{}_ok", nm)).unwrap();
    let i = builder
        .build_float_to_signed_int(x, i32t, &format!("{}_i", nm))
        .unwrap();
    builder
        .build_select(
            ok,
            i,
            i32t.const_int(0x8000_0000, false),
            &format!("{}_cvt", nm),
        )
        .unwrap()
        .into_int_value()
}

fn load_at<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    g: PointerValue<'ctx>,
    i: IntValue<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    let p = unsafe { builder.build_in_bounds_gep(f32t, g, &[i], &format!("{}_p", nm)) }.unwrap();
    builder.build_load(f32t, p, nm).unwrap().into_float_value()
}

/// One sample of `tabread~` (`onset` None) or `tabread4~` over `t` at index `x` (+ `onset`).
pub(in crate::slice0) fn tabsig_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    x: FloatValue<'ctx>,
    onset: Option<FloatValue<'ctx>>,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let n = t.data.len() as u64;
    if !t.interp {
        let g = table_global(module, f32t, t);
        let max = i32t.const_int(n - 1, false);
        // `int index = *in` (cvttss2si; f32 has no value in (-2^31 - 1, -2^31)).
        let i = cvtt_i32(builder, i32t, x, -2147483649.0, "tr");
        let neg = builder
            .build_int_compare(I::SLT, i, i32t.const_zero(), "tr_neg")
            .unwrap();
        let hi = builder.build_int_compare(I::SGT, i, max, "tr_hi").unwrap();
        let i1 = builder
            .build_select(hi, max, i, "tr_min")
            .unwrap()
            .into_int_value();
        let i2 = builder
            .build_select(neg, i32t.const_zero(), i1, "tr_idx")
            .unwrap()
            .into_int_value();
        return load_at(builder, f32t, g, i2, "tr_v");
    }
    // tabread4~: a table of fewer than 4 points outputs zeros (`maxindex = n - 3 < 1`).
    if n < 4 {
        return f32t.const_zero();
    }
    let g = table_global(module, f32t, t);
    let f64t = module.get_context().f64_type();
    let xd = builder.build_float_ext(x, f64t, "tr4_xd").unwrap();
    let od = match onset {
        Some(o) => builder.build_float_ext(o, f64t, "tr4_od").unwrap(),
        None => f64t.const_zero(),
    };
    let fi = builder.build_float_add(xd, od, "tr4_fi").unwrap();
    let i = cvtt_i32(builder, i32t, fi, -2147483649.0, "tr4");
    let maxi = i32t.const_int(n - 3, false);
    let low = builder
        .build_int_compare(I::SLT, i, i32t.const_int(1, false), "tr4_lo")
        .unwrap();
    let high = builder
        .build_int_compare(I::SGT, i, maxi, "tr4_hi")
        .unwrap();
    let id = builder
        .build_signed_int_to_float(i, f64t, "tr4_id")
        .unwrap();
    let fr = builder.build_float_sub(fi, id, "tr4_frd").unwrap();
    let fr = builder.build_float_trunc(fr, f32t, "tr4_fr").unwrap();
    let ihi = builder
        .build_select(high, maxi, i, "tr4_ih")
        .unwrap()
        .into_int_value();
    let idx = builder
        .build_select(low, i32t.const_int(1, false), ihi, "tr4_idx")
        .unwrap()
        .into_int_value();
    let fhi = builder
        .build_select(high, f32t.const_float(1.0), fr, "tr4_fh")
        .unwrap()
        .into_float_value();
    let frac = builder
        .build_select(low, f32t.const_zero(), fhi, "tr4_frac")
        .unwrap()
        .into_float_value();
    let at = |k: i64, nm: &str| {
        let j = builder
            .build_int_add(idx, i32t.const_int(k as u64, true), &format!("{}_j", nm))
            .unwrap();
        load_at(builder, f32t, g, j, nm)
    };
    let a = at(-1, "tr4_a");
    let b = at(0, "tr4_b");
    let c = at(1, "tr4_c");
    let d = at(2, "tr4_d");
    let three = f32t.const_float(3.0);
    let sixth = f32t.const_float(f32::from_bits(0x3e2a_aaab) as f64);
    let one = f32t.const_float(1.0);
    let fsub = |l, r, nm| builder.build_float_sub(l, r, nm).unwrap();
    let fadd = |l, r, nm| builder.build_float_add(l, r, nm).unwrap();
    let fmul = |l, r, nm| builder.build_float_mul(l, r, nm).unwrap();
    let cmb = fsub(c, b, "tr4_cmb");
    let k = fmul(fsub(one, frac, "tr4_1mf"), sixth, "tr4_k");
    let t0 = fadd(
        fmul(cmb, three, "tr4_cmb3"),
        fsub(a, d, "tr4_amd"),
        "tr4_t0",
    );
    let t1 = fmul(t0, frac, "tr4_t1");
    let t2 = fsub(t1, fadd(a, a, "tr4_2a"), "tr4_t2");
    let t3 = fadd(t2, fsub(fmul(b, three, "tr4_3b"), d, "tr4_3bmd"), "tr4_t3");
    let t4 = fadd(fmul(t3, k, "tr4_t3k"), cmb, "tr4_t4");
    fadd(fmul(t4, frac, "tr4_t5"), b, "tr4_out")
}

/// The scalar reference of [`tabsig_sample`] (the unit tests' model of d_array.c as libpd.a computes it).
#[cfg(test)]
pub(in crate::slice0) fn tabsig_ref(data: &[f32], interp: bool, x: f32, onset: f32) -> f32 {
    let cvt = |v: f64| -> i32 {
        if v > -2147483649.0 && v < 2147483648.0 {
            v.trunc() as i32
        } else {
            i32::MIN
        }
    };
    let n = data.len() as i32;
    if !interp {
        let i = cvt(x as f64);
        let i = if i < 0 {
            0
        } else if i > n - 1 {
            n - 1
        } else {
            i
        };
        return data[i as usize];
    }
    let max = n - 3;
    if max < 1 {
        return 0.0;
    }
    let fi = x as f64 + onset as f64;
    let i = cvt(fi);
    let (i, frac) = if i < 1 {
        (1, 0.0f32)
    } else if i > max {
        (max, 1.0f32)
    } else {
        (i, (fi - i as f64) as f32)
    };
    let (a, b, c, d) = (
        data[i as usize - 1],
        data[i as usize],
        data[i as usize + 1],
        data[i as usize + 2],
    );
    let cmb = c - b;
    let k = (1.0 - frac) * f32::from_bits(0x3e2a_aaab);
    let t = (cmb * 3.0 + (a - d)) * frac - (a + a) + (b * 3.0 - d);
    (t * k + cmb) * frac + b
}
