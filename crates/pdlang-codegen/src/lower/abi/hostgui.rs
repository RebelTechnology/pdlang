//! `-fhost-gui`'s box table (docs/DESIGN-host-gui.md section 2): the GUI and message boxes of the patch, listed by
//! their index path from the root canvas, and the two entry points that read the table,
//! `int32_t pdlang_box_count(void)` and `int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info)`.
//!
//! The table is computed from the patch's files ([`pdlang_front::pdtree::Place::pd_boxes`]: every record that takes
//! a box index, abstraction instances inlined), not from the lowering's nodes, so a box the lowering drops (an
//! unconnected GUI) is listed all the same. When the build's [`pdlang_control::control::HostOpts::host_gui`] is set,
//! [`crate::compile::build`] runs the lowering with the patch's source at hand ([`crate::compile::host_gui_source`])
//! and the ctx tail ([`super::emit_ctx_process`]) computes the table and emits the entry points
//! ([`emit_host_gui`]). A build without the flag never computes or emits any of it, so its object is unchanged.

use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::values::PointerValue;
use inkwell::AddressSpace;
use inkwell::IntPredicate;

/// `PDLANG_BOX_IN`: the box takes a user action from the host.
pub(crate) const BOX_IN: u32 = 1;
/// `PDLANG_BOX_OUT`: the box reports its displayed value to the host.
pub(crate) const BOX_OUT: u32 = 2;

/// One entry of the box table: include/pdlang.h's `pdlang_box_info_t`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostBox {
    /// The box's index path from the root canvas, `/`-separated (`12`, `7/3`).
    pub id: String,
    /// The class's canonical name (`tgl` for a `toggle` box).
    pub cls: &'static str,
    /// [`BOX_IN`] | [`BOX_OUT`].
    pub flags: u32,
}

/// Is a box of record `selector` (an `#X obj`'s class `class`) listed, and as what: its canonical class and flags
/// (docs/DESIGN-host-gui.md section 2). The aliases are Pd's creators of the same class (`toggle`, `hslider`,
/// `my_numbox`, `rdb` ...; src/g_toggle.c:379-381, src/g_slider.c:767-771, src/g_numbox.c:759-761,
/// src/g_radio.c:684-690), the renames `control/desugar.rs`'s `PD_CLASS_ALIASES` makes. The old dials `hdl` / `vdl`
/// (src/g_radio.c:742-743, a radio whose output is an `<index> <0|1>` pair) keep their own names, as does ELSE's
/// `knob` (also written `else/knob`). Not listed: `cnv`, graphs, comments and every other object.
pub(crate) fn listed_class(selector: &str, class: Option<&str>) -> Option<(&'static str, u32)> {
    let io = BOX_IN | BOX_OUT;
    match selector {
        "msg" => Some(("msg", BOX_IN)),
        "floatatom" => Some(("floatatom", io)),
        "symbolatom" => Some(("symbolatom", io)),
        "listbox" => Some(("listbox", io)),
        "obj" => match class? {
            "bng" => Some(("bng", io)),
            "tgl" | "toggle" => Some(("tgl", io)),
            "hsl" | "hslider" => Some(("hsl", io)),
            "vsl" | "vslider" => Some(("vsl", io)),
            "nbx" | "my_numbox" => Some(("nbx", io)),
            "hradio" | "rdb" | "radiobut" | "radiobutton" => Some(("hradio", io)),
            "vradio" => Some(("vradio", io)),
            "hdl" => Some(("hdl", io)),
            "vdl" => Some(("vdl", io)),
            "knob" | "else/knob" => Some(("knob", io)),
            "vu" => Some(("vu", BOX_OUT)),
            _ => None,
        },
        _ => None,
    }
}

/// The box table of the patch `path` (text `text`, the `-I` dirs `include`) as the pd modes load it: its listed
/// boxes depth first in file order (a canvas's boxes in index order, each sub-canvas's at the place of its box).
/// The error is the loader's refusal, rendered (none is expected after the build's own load succeeded).
pub(crate) fn box_table(
    path: &str,
    text: &str,
    include: &[String],
) -> Result<Vec<HostBox>, String> {
    let boxes =
        pdlang_front::pdtree::Place::pd_boxes(path, text, include).map_err(|e| match e {
            pdlang_front::pdtree::LoadError::Parse(p) => format!("{:?}", p),
            pdlang_front::pdtree::LoadError::Refused(r) => r.join("\n"),
        })?;
    Ok(boxes
        .iter()
        .filter_map(|b| {
            let (cls, flags) = listed_class(&b.selector, b.class.as_deref())?;
            let id: Vec<String> = b.id.iter().map(usize::to_string).collect();
            Some(HostBox {
                id: id.join("/"),
                cls,
                flags,
            })
        })
        .collect())
}

/// Under `-fhost-gui` ([`crate::compile::host_gui_source`] set), the build's host options with the box table of the
/// patch whose loaded graph is `patch` ([`pdlang_control::control::HostOpts::gui_boxes`]: each entry with its node in
/// `patch`), so the control layer keeps the listed boxes and reports their values; `None` without the flag. The error
/// is the loader's refusal, as [`box_table`]'s.
pub(crate) fn gui_host_opts(
    patch: &pdlang_front::pdparse::Patch,
) -> Option<Result<pdlang_control::control::HostOpts, String>> {
    let src = crate::compile::host_gui_source()?;
    let boxes = match pdlang_front::pdtree::Place::pd_boxes(&src.path, &src.text, &src.include) {
        Ok(b) => b,
        Err(pdlang_front::pdtree::LoadError::Parse(p)) => return Some(Err(format!("{:?}", p))),
        Err(pdlang_front::pdtree::LoadError::Refused(r)) => return Some(Err(r.join("\n"))),
    };
    let mut o = pdlang_control::control::host_opts();
    let listed = boxes
        .iter()
        .filter_map(|b| listed_class(&b.selector, b.class.as_deref()).map(|l| (b, l)));
    for (i, (b, (cls, flags))) in listed.enumerate() {
        o.add_gui_box(i as u32, b.node(patch), cls, flags);
    }
    Some(Ok(o))
}

/// The ctx tail's `-fhost-gui` part: when the build runs under the flag ([`crate::compile::host_gui_source`] is
/// set), the patch's box table and its entry points ([`emit_box_entry_points`]); nothing otherwise. A load that
/// fails here (the build's own load of the same files succeeded) is the build's failure
/// ([`crate::compile::host_gui_failed`]).
pub(crate) fn emit_host_gui<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) {
    let Some(src) = crate::compile::host_gui_source() else {
        return;
    };
    match box_table(&src.path, &src.text, &src.include) {
        Ok(t) => {
            emit_box_entry_points(ctx, module, builder, &t);
            emit_input_stubs(ctx, module, builder);
        }
        Err(e) => crate::compile::host_gui_failed(e),
    }
}

/// A private NUL-terminated string constant `s` named `name`.
fn c_string<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    s: &str,
    name: &str,
) -> PointerValue<'ctx> {
    let v = ctx.const_string(s.as_bytes(), true);
    let g = module.add_global(v.get_type(), None, name);
    g.set_initializer(&v);
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    g.as_pointer_value()
}

/// The box table `boxes` as rodata and its two entry points (both prefixed by `--symbol-prefix`, as every entry
/// point the object defines):
/// - `int32_t pdlang_box_count(void)`: the number of entries;
/// - `int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info)`: for `0 <= index < count` it fills `info`
///   (when not NULL) with entry `index` and returns 1; any other index returns 0 and leaves `info` untouched.
///
/// The entries are `{const char *id; const char *cls; uint32_t flags;}` in the target's C layout; the class names
/// are one string each, shared by the entries.
pub(crate) fn emit_box_entry_points<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    boxes: &[HostBox],
) {
    let i32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let count = i32t.const_int(boxes.len() as u64, false);

    let fcount = module.add_function(
        &crate::compile::entry_sym("pdlang_box_count"),
        i32t.fn_type(&[], false),
        Some(Linkage::External),
    );
    builder.position_at_end(ctx.append_basic_block(fcount, "entry"));
    builder.build_return(Some(&count)).unwrap();

    let st = ctx.struct_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
    let mut classes: Vec<(&str, PointerValue<'ctx>)> = Vec::new();
    let mut entries = Vec::with_capacity(boxes.len());
    for (i, b) in boxes.iter().enumerate() {
        let cls = match classes.iter().find(|(c, _)| *c == b.cls) {
            Some(&(_, p)) => p,
            None => {
                let p = c_string(ctx, module, b.cls, &format!("hg.cls.{}", b.cls));
                classes.push((b.cls, p));
                p
            }
        };
        let id = c_string(ctx, module, &b.id, &format!("hg.id.{}", i));
        entries.push(st.const_named_struct(&[
            id.into(),
            cls.into(),
            i32t.const_int(b.flags as u64, false).into(),
        ]));
    }
    let arr = st.const_array(&entries);
    let table = module.add_global(arr.get_type(), None, "hg.table");
    table.set_initializer(&arr);
    table.set_constant(true);
    table.set_linkage(Linkage::Private);

    let finfo = module.add_function(
        &crate::compile::entry_sym("pdlang_box_info"),
        i32t.fn_type(&[i32t.into(), ptrt.into()], false),
        Some(Linkage::External),
    );
    let idx = finfo.get_nth_param(0).unwrap().into_int_value();
    let info = finfo.get_nth_param(1).unwrap().into_pointer_value();
    let entry = ctx.append_basic_block(finfo, "entry");
    let bcheck = ctx.append_basic_block(finfo, "check");
    let bfill = ctx.append_basic_block(finfo, "fill");
    let bone = ctx.append_basic_block(finfo, "one");
    let bout = ctx.append_basic_block(finfo, "out");
    builder.position_at_end(entry);
    // Unsigned: a negative index is out of range.
    let inrange = builder
        .build_int_compare(IntPredicate::ULT, idx, count, "inrange")
        .unwrap();
    builder
        .build_conditional_branch(inrange, bcheck, bout)
        .unwrap();
    builder.position_at_end(bcheck);
    let isnull = builder.build_is_null(info, "isnull").unwrap();
    builder
        .build_conditional_branch(isnull, bone, bfill)
        .unwrap();
    builder.position_at_end(bfill);
    let zero = i32t.const_zero();
    // SAFETY (of the IR): `idx` < the array's length here.
    let elem = unsafe {
        builder
            .build_in_bounds_gep(
                arr.get_type(),
                table.as_pointer_value(),
                &[zero, idx],
                "elem",
            )
            .unwrap()
    };
    let fields: [inkwell::types::BasicTypeEnum; 3] = [ptrt.into(), ptrt.into(), i32t.into()];
    for (k, ty) in (0u32..).zip(fields) {
        let src = builder.build_struct_gep(st, elem, k, "src").unwrap();
        let v = builder.build_load(ty, src, "v").unwrap();
        let dst = builder.build_struct_gep(st, info, k, "dst").unwrap();
        builder.build_store(dst, v).unwrap();
    }
    builder.build_unconditional_branch(bone).unwrap();
    builder.position_at_end(bone);
    builder
        .build_return(Some(&i32t.const_int(1, false)))
        .unwrap();
    builder.position_at_end(bout);
    builder.build_return(Some(&zero)).unwrap();
}

/// `-fhost-gui`'s report (docs/DESIGN-host-gui.md section 4, "One call per box per pdlang_process"): the internal
/// `void pdlang_gui_report(ptr base, ptr ctx)` that `pdlang_process` calls once at its end, after every block's
/// dispatch. It walks the plan's display entries ([`pdlang_control::control::QueuePlan::gui`], a rodata table of
/// `{index, value word, n, shown word, ts word}`, box-index order) and, for each box whose value cells differ bitwise
/// from its shown cells (every box on the first call, the plan's `gui_first` cell 0), copies the value to the shown
/// cells and calls the host import `void pdlang_host_gui(ctx, int32_t index, uint32_t ts, const pdlang_atom *atoms,
/// int32_t n)` with the value as `n` float atoms and the ts of its last change. The builder is left where it was.
pub(crate) fn build_gui_report<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &crate::lower::QLayout,
) -> inkwell::values::FunctionValue<'ctx> {
    let ctx = module.get_context();
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();
    let saved = builder.get_insert_block();
    let host = module.get_function("pdlang_host_gui").unwrap_or_else(|| {
        let ty = voidt.fn_type(
            &[
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
                i32t.into(),
            ],
            false,
        );
        module.add_function("pdlang_host_gui", ty, Some(Linkage::External))
    });
    let f = module.add_function(
        "pdlang_gui_report",
        voidt.fn_type(&[ptrt.into(), ptrt.into()], false),
        Some(Linkage::Private),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let pctx = f.get_nth_param(1).unwrap().into_pointer_value();
    let entry_ty = i32t.array_type(5);
    let rows: Vec<_> = q
        .gui
        .iter()
        .map(|g| {
            let w = |c: u32| i32t.const_int(lay.cw(c as usize) as u64, false);
            i32t.const_array(&[
                i32t.const_int(g.index as u64, false),
                w(g.cell),
                i32t.const_int(g.n as u64, false),
                w(g.shown),
                w(g.ts),
            ])
        })
        .collect();
    let tab_ty = entry_ty.array_type(rows.len() as u32);
    let tab = module.add_global(tab_ty, None, "pdlang_gui_table");
    tab.set_initializer(&entry_ty.const_array(&rows));
    tab.set_constant(true);
    tab.set_linkage(Linkage::Private);
    let nmax = q.gui.iter().map(|g| g.n).max().unwrap_or(1);
    let atom_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    let atoms_ty = atom_ty.array_type(nmax);

    let bentry = ctx.append_basic_block(f, "entry");
    let bhead = ctx.append_basic_block(f, "head");
    let bcmp = ctx.append_basic_block(f, "cmp");
    let bcmp_next = ctx.append_basic_block(f, "cmp.next");
    let bdecide = ctx.append_basic_block(f, "decide");
    let bcall = ctx.append_basic_block(f, "call");
    let bcopy = ctx.append_basic_block(f, "copy");
    let bcopy_done = ctx.append_basic_block(f, "copy.done");
    let bnext = ctx.append_basic_block(f, "next");
    let bout = ctx.append_basic_block(f, "out");
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    let word =
        |w: inkwell::values::IntValue<'ctx>, nm: &str| crate::lower::qw(builder, base, w, nm);

    builder.position_at_end(bentry);
    let atoms = builder.build_alloca(atoms_ty, "gui.atoms").unwrap();
    let firstp = crate::lower::qwc(builder, base, lay.cw(q.gui_first as usize), "gui.firstp");
    let first = builder
        .build_load(i32t, firstp, "gui.first")
        .unwrap()
        .into_int_value();
    let all = builder
        .build_int_compare(IntPredicate::EQ, first, zero, "gui.all")
        .unwrap();
    builder.build_unconditional_branch(bhead).unwrap();

    // head: entry i (phi); its fields
    builder.position_at_end(bhead);
    let i = builder.build_phi(i32t, "i").unwrap();
    i.add_incoming(&[(&zero, bentry)]);
    let iv = i.as_basic_value().into_int_value();
    let field = |k: u64, nm: &str| {
        // SAFETY (of the IR): `i` < the table's length and `k` < 5 here.
        let p = unsafe {
            builder
                .build_in_bounds_gep(
                    tab_ty,
                    tab.as_pointer_value(),
                    &[zero, iv, i32t.const_int(k, false)],
                    nm,
                )
                .unwrap()
        };
        builder.build_load(i32t, p, nm).unwrap().into_int_value()
    };
    let index = field(0, "gui.index");
    let cell = field(1, "gui.cell");
    let n = field(2, "gui.n");
    let shown = field(3, "gui.shown");
    let ts = field(4, "gui.tsw");
    builder.build_unconditional_branch(bcmp).unwrap();

    // cmp: k over the value words; `diff` = some word's bits differ from its shown word's
    builder.position_at_end(bcmp);
    let k = builder.build_phi(i32t, "k").unwrap();
    let diff = builder.build_phi(ctx.bool_type(), "diff").unwrap();
    k.add_incoming(&[(&zero, bhead)]);
    diff.add_incoming(&[(&all, bhead)]);
    let kv = k.as_basic_value().into_int_value();
    let dv = diff.as_basic_value().into_int_value();
    let vw = builder.build_int_add(cell, kv, "gui.vw").unwrap();
    let sw = builder.build_int_add(shown, kv, "gui.sw").unwrap();
    let vbits = builder
        .build_load(i32t, word(vw, "gui.vp"), "gui.vbits")
        .unwrap()
        .into_int_value();
    let sbits = builder
        .build_load(i32t, word(sw, "gui.sp"), "gui.sbits")
        .unwrap()
        .into_int_value();
    let ne = builder
        .build_int_compare(IntPredicate::NE, vbits, sbits, "gui.ne")
        .unwrap();
    let d2 = builder.build_or(dv, ne, "gui.d").unwrap();
    let k2 = builder.build_int_add(kv, one, "k.next").unwrap();
    builder.build_unconditional_branch(bcmp_next).unwrap();
    builder.position_at_end(bcmp_next);
    let more = builder
        .build_int_compare(IntPredicate::ULT, k2, n, "gui.more")
        .unwrap();
    k.add_incoming(&[(&k2, bcmp_next)]);
    diff.add_incoming(&[(&d2, bcmp_next)]);
    builder
        .build_conditional_branch(more, bcmp, bdecide)
        .unwrap();

    builder.position_at_end(bdecide);
    builder.build_conditional_branch(d2, bcopy, bnext).unwrap();

    // copy: each value word to its shown word and into atom j (type 1, a float)
    builder.position_at_end(bcopy);
    let j = builder.build_phi(i32t, "j").unwrap();
    j.add_incoming(&[(&zero, bdecide)]);
    let jv = j.as_basic_value().into_int_value();
    let vw = builder.build_int_add(cell, jv, "gui.cvw").unwrap();
    let sw = builder.build_int_add(shown, jv, "gui.csw").unwrap();
    let bits = builder
        .build_load(i32t, word(vw, "gui.cvp"), "gui.cbits")
        .unwrap()
        .into_int_value();
    builder.build_store(word(sw, "gui.csp"), bits).unwrap();
    // SAFETY (of the IR): `j` < n <= the alloca's length.
    let ap = unsafe {
        builder
            .build_in_bounds_gep(atoms_ty, atoms, &[zero, jv], "gui.ap")
            .unwrap()
    };
    let p0 = builder.build_struct_gep(atom_ty, ap, 0, "gui.a0").unwrap();
    builder.build_store(p0, one).unwrap();
    let p1 = builder.build_struct_gep(atom_ty, ap, 1, "gui.a1").unwrap();
    let fv = builder.build_bit_cast(bits, f32t, "gui.f").unwrap();
    builder.build_store(p1, fv).unwrap();
    let p2 = builder.build_struct_gep(atom_ty, ap, 2, "gui.a2").unwrap();
    builder.build_store(p2, ptrt.const_null()).unwrap();
    let j2 = builder.build_int_add(jv, one, "j.next").unwrap();
    j.add_incoming(&[(&j2, bcopy)]);
    let cmore = builder
        .build_int_compare(IntPredicate::ULT, j2, n, "gui.cmore")
        .unwrap();
    builder
        .build_conditional_branch(cmore, bcopy, bcopy_done)
        .unwrap();
    builder.position_at_end(bcopy_done);
    builder.build_unconditional_branch(bcall).unwrap();

    builder.position_at_end(bcall);
    let tsv = builder
        .build_load(i32t, word(ts, "gui.tsp"), "gui.ts")
        .unwrap()
        .into_int_value();
    builder
        .build_call(
            host,
            &[
                pctx.into(),
                index.into(),
                tsv.into(),
                atoms.into(),
                n.into(),
            ],
            "",
        )
        .unwrap();
    builder.build_unconditional_branch(bnext).unwrap();

    builder.position_at_end(bnext);
    let i2 = builder.build_int_add(iv, one, "i.next").unwrap();
    i.add_incoming(&[(&i2, bnext)]);
    let imore = builder
        .build_int_compare(
            IntPredicate::ULT,
            i2,
            i32t.const_int(q.gui.len() as u64, false),
            "gui.imore",
        )
        .unwrap();
    builder
        .build_conditional_branch(imore, bhead, bout)
        .unwrap();

    builder.position_at_end(bout);
    builder.build_store(firstp, one).unwrap();
    builder.build_return(None).unwrap();
    if let Some(bb) = saved {
        builder.position_at_end(bb);
    }
    f
}

/// `-fhost-gui`'s two input entry points before the user action is lowered: `int32_t pdlang_gui_input(void *ctx,
/// int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n)` and `int32_t pdlang_box_click(void *ctx,
/// int32_t index, double delay_ms)`, both refusing every call (0), so a host that names them links.
pub(crate) fn emit_input_stubs<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) {
    let i32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let f64t = ctx.f64_type();
    let input = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            f64t.into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let click = i32t.fn_type(&[ptrt.into(), i32t.into(), f64t.into()], false);
    for (name, ty) in [("pdlang_gui_input", input), ("pdlang_box_click", click)] {
        let f = module.add_function(
            &crate::compile::entry_sym(name),
            ty,
            Some(Linkage::External),
        );
        builder.position_at_end(ctx.append_basic_block(f, "entry"));
        builder.build_return(Some(&i32t.const_zero())).unwrap();
    }
}

#[cfg(test)]
#[path = "hostgui_tests.rs"]
mod hostgui_tests;
