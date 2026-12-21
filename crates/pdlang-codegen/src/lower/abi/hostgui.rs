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
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

/// `PDLANG_BOX_IN`: the box takes a user action from the host.
pub(crate) const BOX_IN: u32 = 1;
/// `PDLANG_BOX_OUT`: the box reports its displayed value to the host.
pub(crate) const BOX_OUT: u32 = 2;

/// One entry of the box table: include/pdlang.h's `pdlang_box_info_t`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostBox {
    /// The box's index path from the root canvas, `/`-separated (`12`, `7/3`).
    pub(crate) id: String,
    /// The class's canonical name (`tgl` for a `toggle` box).
    pub(crate) cls: &'static str,
    /// [`BOX_IN`] | [`BOX_OUT`].
    pub(crate) flags: u32,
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
pub(crate) fn box_table(path: &str, text: &str, include: &[String]) -> Result<Vec<HostBox>, Diag> {
    let boxes =
        pdlang_front::pdtree::Place::pd_boxes(path, text, include).map_err(|e| match e {
            pdlang_front::pdtree::LoadError::Parse(p) => format!("{:?}", p),
            pdlang_front::pdtree::LoadError::Refused(r) => pdlang_front::pdtree::refusal_lines(&r),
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
) -> Option<Result<pdlang_control::control::HostOpts, Diag>> {
    let src = crate::compile::host_gui_source()?;
    let boxes = match pdlang_front::pdtree::Place::pd_boxes(&src.path, &src.text, &src.include) {
        Ok(b) => b,
        Err(pdlang_front::pdtree::LoadError::Parse(p)) => return Some(Err(diag!("{:?}", p))),
        Err(pdlang_front::pdtree::LoadError::Refused(r)) => {
            return Some(Err(pdlang_front::pdtree::refusal_lines(&r).into()))
        }
    };
    let mut o = pdlang_control::control::host_opts();
    o.gui_table = true;
    let listed = boxes
        .iter()
        .filter_map(|b| listed_class(&b.selector, b.class.as_deref()).map(|l| (b, l)));
    for (i, (b, (cls, flags))) in listed.enumerate() {
        let node = b.node(patch);
        o.add_gui_box(i as u32, node, cls, flags);
        if let Some(n) = node.and_then(|n| patch.node(NodeId::from_untyped(n))) {
            o.set_gui_record(i as u32, n);
        }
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
    input: Option<(&super::StateAlloc<'ctx>, &super::CtlRt<'ctx>)>,
) {
    let Some(src) = crate::compile::host_gui_source() else {
        return;
    };
    match box_table(&src.path, &src.text, &src.include) {
        Ok(t) => {
            let q = input.and_then(|(_, cl)| cl.queue.as_ref());
            let (ins, outs): (Vec<u32>, Vec<u32>) = match q {
                Some(q) if q.push.is_some() => {
                    (q.gui_in.iter().map(|g| g.0).collect(), q.gui_out.clone())
                }
                Some(q) => (Vec::new(), q.gui_out.clone()),
                None => (Vec::new(), Vec::new()),
            };
            let nodes = pdlang_control::control::host_opts().gui_boxes;
            let node = |i: u32| nodes.iter().find(|b| b.index == i).and_then(|b| b.node);
            dead_box_warnings(&t, &ins, &outs, node)
                .into_iter()
                .for_each(pdlang_control::control::warn::emit);
            emit_box_entry_points(ctx, module, builder, &t);
            match input.filter(|(_, cl)| {
                cl.queue
                    .as_ref()
                    .is_some_and(|q| q.push.is_some() && !q.gui_in.is_empty())
            }) {
                Some((st, cl)) => emit_gui_input(ctx, module, builder, st, cl, t.len()),
                None => emit_input_stubs(ctx, module, builder),
            }
        }
        Err(e) => crate::compile::host_gui_failed(e),
    }
}

/// The `host-gui-box` warnings of a `-fhost-gui` build (a warning, which
/// `-Werror=host-gui-box` makes an error for a strict host): one per box of the table `t` that is listed IN but has
/// no input target (its index not in `ins`: `pdlang_gui_input` / `pdlang_box_click` on it answer 0), or listed OUT
/// but has no display entry (not in `outs`: `pdlang_host_gui` never reports it). Such a box is one the build
/// lowers, refuses or drops as without the flag (docs/DESIGN-host-gui.md section 4, "`-Wdropped-box` and
/// `-Wnever-fires` under the flag"), e.g. a named atom box. `node` gives a box's node in the loaded patch, which
/// the driver places the warning at.
pub(crate) fn dead_box_warnings(
    t: &[HostBox],
    ins: &[u32],
    outs: &[u32],
    node: impl Fn(u32) -> Option<usize>,
) -> Vec<pdlang_control::control::warn::Warning> {
    use pdlang_control::control::warn::{Warning, HOST_GUI_BOX};
    let mut v = Vec::new();
    for (i, b) in t.iter().enumerate() {
        let i = i as u32;
        let no_in = b.flags & BOX_IN != 0 && !ins.contains(&i);
        let no_out = b.flags & BOX_OUT != 0 && !outs.contains(&i);
        let what = match (no_in, no_out) {
            (false, false) => continue,
            (true, false) if b.cls == "msg" => {
                "takes no click from the host (`pdlang_box_click` on it answers 0)"
            }
            (true, false) => "takes no user action from the host (`pdlang_gui_input` on it answers 0)",
            (false, true) => "never reports its displayed value (`pdlang_host_gui` is never called for it)",
            (true, true) => {
                "takes no user action from the host (`pdlang_gui_input` on it answers 0) and never reports its \
                 displayed value (`pdlang_host_gui` is never called for it)"
            }
        };
        let n = node(i);
        let at = match n {
            Some(n) => format!("`{}` (node {})", b.cls, n),
            None => format!("`{}`", b.cls),
        };
        v.push(Warning::new(
            HOST_GUI_BOX,
            n.map(NodeId::from_untyped),
            format!(
                "control: {}: listed box {} (id `{}`) {}: pdlang does not lower this form of the box in this \
                 build",
                at, i, b.id, what
            ),
        )
        .about(b.cls));
    }
    v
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

/// The bit of a display row's count word that marks a `bng`'s entry (`QGui::bang`).
const BANG_ENTRY: u32 = 1 << 31;
/// The bit of a display row's count word that marks a `symbolatom`'s entry (`QGui::sym`).
const SYM_ENTRY: u32 = 1 << 30;
/// The bit of a display row's count word that marks a `listbox`'s entry (`QGui::list`).
const LIST_ENTRY: u32 = 1 << 29;

/// `-fhost-gui`'s report (docs/DESIGN-host-gui.md section 4, "One call per box per pdlang_process"): the internal
/// `void pdlang_gui_report(ptr base, ptr ctx)` that `pdlang_process` calls once at its end, after every block's
/// dispatch. It walks the plan's display entries ([`pdlang_control::control::QueuePlan::gui`], a rodata table of
/// `{index, value word, n, shown word, ts word}`, box-index order) and, for each box whose value cells differ bitwise
/// from its shown cells (every box on the first call, the plan's `gui_first` cell 0), copies the value to the shown
/// cells and calls the host import `void pdlang_host_gui(ctx, int32_t index, uint32_t ts, const pdlang_atom *atoms,
/// int32_t n)` with the value as `n` float atoms and the ts of its last change; a `bng`'s entry ([`BANG_ENTRY`]) is
/// its bang counter, reported with no atoms when it moved (on the first call too only when it moved); a
/// `symbolatom`'s ([`SYM_ENTRY`]) and a `listbox`'s ([`LIST_ENTRY`]) atoms are typed ([`emit_typed_atoms`]). The
/// builder is left where it was.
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
                w(g.cell.get()),
                i32t.const_int(
                    (g.n | if g.bang { BANG_ENTRY } else { 0 }
                        | if g.sym { SYM_ENTRY } else { 0 }
                        | if g.list { LIST_ENTRY } else { 0 }) as u64,
                    false,
                ),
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
    // A plan with a `symbolatom` or `listbox` entry: the atoms' types and count are the entry's own (the count in
    // this alloca), written after the copy.
    let typed = q.gui.iter().any(|g| g.sym || g.list);
    let ncallp = typed.then(|| builder.build_alloca(i32t, "gui.ncallp").unwrap());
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
    let nraw = field(2, "gui.n");
    let n = if typed {
        builder
            .build_and(
                nraw,
                i32t.const_int(!(SYM_ENTRY | LIST_ENTRY) as u64, false),
                "gui.nt",
            )
            .unwrap()
    } else {
        nraw
    };
    let shown = field(3, "gui.shown");
    let ts = field(4, "gui.tsw");
    // A `bng`'s entry (bit 31 of its count, [`BANG_ENTRY`]): its counter is compared as a value word, reported with
    // no atoms, and not on the first call unless it moved. Emitted only for a plan with one.
    let (n, ncall, all) = if q.gui.iter().any(|g| g.bang) {
        let bang = builder
            .build_and(n, i32t.const_int(BANG_ENTRY as u64, false), "gui.bangw")
            .unwrap();
        let bang = builder
            .build_int_compare(IntPredicate::NE, bang, zero, "gui.bang")
            .unwrap();
        let nw = builder
            .build_and(n, i32t.const_int(!BANG_ENTRY as u64, false), "gui.nw")
            .unwrap();
        let ncall = builder
            .build_select(bang, zero, nw, "gui.ncall")
            .unwrap()
            .into_int_value();
        let shown = builder.build_not(bang, "gui.notbang").unwrap();
        let all = builder.build_and(all, shown, "gui.all.i").unwrap();
        (nw, ncall, all)
    } else {
        (n, n, all)
    };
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
    if let Some(ncallp) = ncallp {
        emit_typed_atoms(
            module,
            builder,
            q,
            f,
            [atoms, ncallp],
            (atoms_ty, atom_ty),
            [nraw, ncall, cell],
            &word,
            bcall,
        );
    } else {
        builder.build_unconditional_branch(bcall).unwrap();
    }

    builder.position_at_end(bcall);
    let ncall = match ncallp {
        Some(p) => builder
            .build_load(i32t, p, "gui.ncall")
            .unwrap()
            .into_int_value(),
        None => ncall,
    };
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
                ncall.into(),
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

/// [`build_gui_report`]'s atoms of a `symbolatom` or `listbox` entry, emitted at the builder's block (after the copy
/// wrote each value word as a float atom) and ending in a branch to `bcall`; `nraw` is the row's count word, `ncall`
/// the count of any other entry and `cell` its first value word. The call's count goes to `ncallp`:
/// - a `symbolatom` ([`SYM_ENTRY`]): atom 0 the symbol whose id is the value word's f32 value, the string of the
///   plan's symbol table (`pdlang_qsyms`, shared with the queue's prints), count 1;
/// - a `listbox` ([`LIST_ENTRY`]): word 0 the header of the atoms' kinds as its f32 value, so the count is its low
///   byte and atom `j` (word `1 + j`) a float or, of kind 2, the symbol of that id.
#[allow(clippy::too_many_arguments)]
fn emit_typed_atoms<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    f: inkwell::values::FunctionValue<'ctx>,
    [atoms, ncallp]: [PointerValue<'ctx>; 2],
    (atoms_ty, atom_ty): (
        inkwell::types::ArrayType<'ctx>,
        inkwell::types::StructType<'ctx>,
    ),
    [nraw, ncall, cell]: [inkwell::values::IntValue<'ctx>; 3],
    word: &dyn Fn(inkwell::values::IntValue<'ctx>, &str) -> PointerValue<'ctx>,
    bcall: inkwell::basic_block::BasicBlock<'ctx>,
) {
    let ctx = module.get_context();
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    let syms: Vec<String> = if q.syms.is_empty() {
        vec![String::new()]
    } else {
        q.syms.clone()
    };
    let ((gb, bty), (go, oty)) = crate::lower::queue_gen::qsym_globals(module, &syms);
    let nsyms = i32t.const_int(syms.len() as u64, false);
    let sat = module
        .get_function("llvm.fptoui.sat.i32.f32")
        .unwrap_or_else(|| {
            let ty = i32t.fn_type(&[f32t.into()], false);
            module.add_function("llvm.fptoui.sat.i32.f32", ty, None)
        });
    // The string of the symbol whose id is the f32 value of `bits` (saturated, so a list's float atom, whose string
    // is not used, reads a valid id too; an id past the table reads id 0, the empty symbol).
    let sym_str = |bits: inkwell::values::IntValue<'ctx>| {
        let fv = builder
            .build_bit_cast(bits, f32t, "gs.f")
            .unwrap()
            .into_float_value();
        let id = builder
            .build_call(sat, &[fv.into()], "gs.id")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap()
            .into_int_value();
        let inr = builder
            .build_int_compare(IntPredicate::ULT, id, nsyms, "gs.inr")
            .unwrap();
        let id = builder
            .build_select(inr, id, zero, "gs.idc")
            .unwrap()
            .into_int_value();
        // SAFETY (of the IR): id < the offset table's length, and each offset is a string's start in the blob.
        let op = unsafe {
            builder.build_in_bounds_gep(oty, go.as_pointer_value(), &[zero, id], "gs.op")
        }
        .unwrap();
        let off = builder
            .build_load(i32t, op, "gs.off")
            .unwrap()
            .into_int_value();
        unsafe { builder.build_in_bounds_gep(bty, gb.as_pointer_value(), &[zero, off], "gs.s") }
            .unwrap()
    };
    let set_atom = |j: inkwell::values::IntValue<'ctx>,
                    ty: inkwell::values::IntValue<'ctx>,
                    s: PointerValue<'ctx>| {
        // SAFETY (of the IR): j < the entry's value words <= the alloca's length.
        let ap =
            unsafe { builder.build_in_bounds_gep(atoms_ty, atoms, &[zero, j], "gs.ap") }.unwrap();
        let p0 = builder.build_struct_gep(atom_ty, ap, 0, "gs.a0").unwrap();
        builder.build_store(p0, ty).unwrap();
        let p2 = builder.build_struct_gep(atom_ty, ap, 2, "gs.a2").unwrap();
        builder.build_store(p2, s).unwrap();
        ap
    };
    builder.build_store(ncallp, ncall).unwrap();
    let bsym = ctx.append_basic_block(f, "gui.sym");
    let bnsym = ctx.append_basic_block(f, "gui.nsym");
    let blist = ctx.append_basic_block(f, "gui.list");
    let bloop = ctx.append_basic_block(f, "gui.latom");
    let bbody = ctx.append_basic_block(f, "gui.lbody");
    let flag = |bit: u32, nm: &str| {
        let b = builder
            .build_and(nraw, i32t.const_int(bit as u64, false), nm)
            .unwrap();
        builder
            .build_int_compare(IntPredicate::NE, b, zero, nm)
            .unwrap()
    };
    let issym = flag(SYM_ENTRY, "gui.issym");
    builder
        .build_conditional_branch(issym, bsym, bnsym)
        .unwrap();
    builder.position_at_end(bsym);
    let bits = builder
        .build_load(i32t, word(cell, "gs.vp"), "gs.bits")
        .unwrap()
        .into_int_value();
    let s = sym_str(bits);
    set_atom(zero, i32t.const_int(2, false), s);
    builder.build_unconditional_branch(bcall).unwrap();
    builder.position_at_end(bnsym);
    let islist = flag(LIST_ENTRY, "gui.islist");
    builder
        .build_conditional_branch(islist, blist, bcall)
        .unwrap();
    builder.position_at_end(blist);
    let hbits = builder
        .build_load(i32t, word(cell, "gl.hp"), "gl.hbits")
        .unwrap()
        .into_int_value();
    let hf = builder
        .build_bit_cast(hbits, f32t, "gl.hf")
        .unwrap()
        .into_float_value();
    let h = builder
        .build_float_to_unsigned_int(hf, i32t, "gl.h")
        .unwrap();
    let cnt = builder
        .build_and(h, i32t.const_int(0xff, false), "gl.cnt")
        .unwrap();
    builder.build_store(ncallp, cnt).unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    // j over the atoms: atom j from word 1 + j, its kind from the header
    builder.position_at_end(bloop);
    let j = builder.build_phi(i32t, "gl.j").unwrap();
    j.add_incoming(&[(&zero, blist)]);
    let jv = j.as_basic_value().into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, jv, cnt, "gl.more")
        .unwrap();
    builder
        .build_conditional_branch(more, bbody, bcall)
        .unwrap();
    builder.position_at_end(bbody);
    let w = builder
        .build_int_add(
            builder.build_int_add(cell, one, "gl.w0").unwrap(),
            jv,
            "gl.w",
        )
        .unwrap();
    let bits = builder
        .build_load(i32t, word(w, "gl.vp"), "gl.bits")
        .unwrap()
        .into_int_value();
    let sh = builder
        .build_int_add(
            builder.build_left_shift(jv, one, "gl.j2").unwrap(),
            i32t.const_int(8, false),
            "gl.sh",
        )
        .unwrap();
    let kind = builder
        .build_and(
            builder.build_right_shift(h, sh, false, "gl.k0").unwrap(),
            i32t.const_int(3, false),
            "gl.kind",
        )
        .unwrap();
    let issym = builder
        .build_int_compare(IntPredicate::EQ, kind, i32t.const_int(2, false), "gl.issym")
        .unwrap();
    let s = sym_str(bits);
    let s = builder
        .build_select(issym, s, ptrt.const_null(), "gl.s")
        .unwrap()
        .into_pointer_value();
    let ap = set_atom(jv, kind, s);
    let p1 = builder.build_struct_gep(atom_ty, ap, 1, "gl.a1").unwrap();
    let fv = builder.build_bit_cast(bits, f32t, "gl.f").unwrap();
    let fv = builder
        .build_select(issym, f32t.const_zero().into(), fv, "gl.fv")
        .unwrap();
    builder.build_store(p1, fv).unwrap();
    let j2 = builder.build_int_add(jv, one, "gl.j1").unwrap();
    j.add_incoming(&[(&j2, bbody)]);
    builder.build_unconditional_branch(bloop).unwrap();
}

/// `-fhost-gui`'s two input entry points (docs/DESIGN-host-gui.md section 4, "A GUI input is a host node" and "Index
/// addressing"), for a plan with an input entry (`QueuePlan::gui_in`) and the box table's `count` entries:
/// - `int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n)`:
///   answers 0 for an index out of range, a box without an input target (an OUT-only box, a class whose action is
///   not lowered), a `msg` box, `n` past `--max-host-atoms`, a count the target does not take (the entry's kind
///   mask: a slider takes 1 float, a `tgl` also none, its click), an atom of a kind the box does not take (a float
///   box takes floats, a `symbolatom` a symbol, a `listbox` both: `hg.kinds`), a symbol the plan's table does not
///   name, and a full pending pool (`pdlang_q_push`); otherwise it clips a float to the box's range (a radio's
///   truncated to an integer first, section 3 "Clipping"), queues the message at the target (with the header of its
///   atoms' kinds where a box takes symbols) and answers 1.
/// - `int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms)`: answers 0 for any box but a `msg` and a
///   full pool; otherwise it queues a bang at the box's target (which runs it as a float 0 into the box) and answers 1.
///
/// The rodata: one index word per listed box ([`crate::lower::queue_init::gui_input_word`], -1 without a target)
/// and, when a box clips, one `{lo, hi}` f32 pair per listed box (an unclipped box's is -inf, +inf).
fn emit_gui_input<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &super::StateAlloc<'ctx>,
    cl: &super::CtlRt<'ctx>,
    count: usize,
) {
    use crate::lower::queue_init::{host_float_header, GUI_WORD_CLICK, GUI_WORD_TRUNC};
    let q = cl.queue.as_ref().expect("a queue");
    let push = q.push.expect("pdlang_q_push");
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let na = q.send_atoms;
    let zero = i32t.const_zero();
    let mut words = vec![-1i32; count];
    let mut ranges = vec![(f32::NEG_INFINITY, f32::INFINITY); count];
    let mut kinds = vec![0u32; count];
    for (i, w, r, k) in &q.gui_in {
        if let Some(slot) = words.get_mut(*i as usize) {
            *slot = *w;
            kinds[*i as usize] = *k;
            if let Some(r) = r {
                ranges[*i as usize] = *r;
            }
        }
    }
    let clips = q.gui_in.iter().any(|g| g.2.is_some());
    let hdr_arg = push.count_params() == 7;
    // A box that takes a symbol atom (a `symbolatom`, a `listbox`): the kinds each box takes, one rodata word per
    // listed box, and the symbol lookup `pdlang_send` shares (built here when it has none). A plan without one
    // keeps the floats-only path.
    let typed = q.gui_in.iter().any(|g| g.3 & 2 != 0);
    let kinds_tab = typed.then(|| {
        let g = module.add_global(i32t.array_type(count as u32), None, "hg.kinds");
        g.set_linkage(Linkage::Private);
        g.set_constant(true);
        g.set_unnamed_addr(true);
        let kw: Vec<_> = kinds
            .iter()
            .map(|k| i32t.const_int(*k as u64, false))
            .collect();
        g.set_initializer(&i32t.const_array(&kw));
        g
    });
    let symid = (typed && !q.gui_syms.is_empty()).then(|| {
        module.get_function("pdlang_q_symid").unwrap_or_else(|| {
            crate::lower::queue_gen::build_qsym_lookup(module, builder, &q.gui_syms)
        })
    });
    let tab_ty = i32t.array_type(count as u32);
    let tab = module.add_global(tab_ty, None, "hg.in");
    tab.set_linkage(Linkage::Private);
    tab.set_constant(true);
    tab.set_unnamed_addr(true);
    let tw: Vec<_> = words
        .iter()
        .map(|w| i32t.const_int(*w as u32 as u64, false))
        .collect();
    tab.set_initializer(&i32t.const_array(&tw));
    let pair_ty = f32t.array_type(2);
    let rng_ty = pair_ty.array_type(count as u32);
    let rng = clips.then(|| {
        let g = module.add_global(rng_ty, None, "hg.range");
        g.set_linkage(Linkage::Private);
        g.set_constant(true);
        g.set_unnamed_addr(true);
        let rows: Vec<_> = ranges
            .iter()
            .map(|(lo, hi)| {
                f32t.const_array(&[f32t.const_float(*lo as f64), f32t.const_float(*hi as f64)])
            })
            .collect();
        g.set_initializer(&pair_ty.const_array(&rows));
        g
    });
    let off =
        |v: PointerValue<'ctx>| (st.slot_byte_off(st.index_of(v)) / super::CTX_SLOT_BYTES) as usize;
    let atom_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);

    // The entry word of `idx`, or a branch to `bno` (an index out of range, a box without a target).
    let word = |f: inkwell::values::FunctionValue<'ctx>,
                idx: inkwell::values::IntValue<'ctx>,
                bno: inkwell::basic_block::BasicBlock<'ctx>| {
        let blook = ctx.append_basic_block(f, "look");
        let bin = ctx.append_basic_block(f, "in");
        let inr = builder
            .build_int_compare(
                IntPredicate::ULT,
                idx,
                i32t.const_int(count as u64, false),
                "inr",
            )
            .unwrap();
        builder.build_conditional_branch(inr, blook, bno).unwrap();
        builder.position_at_end(blook);
        // SAFETY (of the IR): idx < count, checked above.
        let ep = unsafe {
            builder
                .build_in_bounds_gep(tab_ty, tab.as_pointer_value(), &[zero, idx], "entp")
                .unwrap()
        };
        let w = builder
            .build_load(i32t, ep, "ent")
            .unwrap()
            .into_int_value();
        let isin = builder
            .build_int_compare(IntPredicate::SGE, w, zero, "isin")
            .unwrap();
        builder.build_conditional_branch(isin, bin, bno).unwrap();
        builder.position_at_end(bin);
        w
    };
    // Queue `n` words of `buf` at the entry `w`'s target (`pdlang_q_push`, with the header `hdr` or that of `n`
    // floats) and return its answer.
    let queue = |f: inkwell::values::FunctionValue<'ctx>,
                 w: inkwell::values::IntValue<'ctx>,
                 buf: PointerValue<'ctx>,
                 n: inkwell::values::IntValue<'ctx>,
                 hdr: Option<inkwell::values::IntValue<'ctx>>| {
        let c = f.get_nth_param(0).unwrap().into_pointer_value();
        let ms = f.get_nth_param(2).unwrap();
        let t = builder
            .build_and(w, i32t.const_int(0xffff, false), "tgt")
            .unwrap();
        let nowp = super::ctx_slot_ptr(builder, c, off(cl.now), "ctl_now");
        let base = super::ctx_slot_ptr(builder, c, off(q.base), "q_state");
        let now = builder.build_load(i32t, nowp, "now").unwrap();
        let mut args: Vec<inkwell::values::BasicMetadataValueEnum> = vec![
            base.into(),
            now.into(),
            t.into(),
            ms.into(),
            buf.into(),
            n.into(),
        ];
        if hdr_arg {
            args.push(hdr.unwrap_or_else(|| host_float_header(builder, n)).into());
        }
        let r = builder
            .build_call(push, &args, "r")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap();
        builder.build_return(Some(&r)).unwrap();
    };

    // pdlang_gui_input
    let fty = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            f64t.into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_gui_input"),
        fty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(f, "entry");
    let bno = ctx.append_basic_block(f, "refuse");
    builder.position_at_end(bno);
    builder.build_return(Some(&zero)).unwrap();
    builder.position_at_end(entry);
    let buf = builder
        .build_array_alloca(f32t, i32t.const_int(na as u64, false), "floats")
        .unwrap();
    // the header of the atoms' kinds, where a box takes a symbol (the floats' is computed otherwise)
    let hdrp = (typed && hdr_arg).then(|| builder.build_alloca(i32t, "hdr").unwrap());
    let idx = f.get_nth_param(1).unwrap().into_int_value();
    let n = f.get_nth_param(4).unwrap().into_int_value();
    let w = word(f, idx, bno);
    // not a `msg` box, and n <= N (a shift past the word is undefined)
    let notclick = builder
        .build_int_compare(
            IntPredicate::EQ,
            builder
                .build_and(w, i32t.const_int(GUI_WORD_CLICK as u64, false), "wclick")
                .unwrap(),
            zero,
            "notclick",
        )
        .unwrap();
    let nok = builder
        .build_int_compare(
            IntPredicate::ULE,
            n,
            i32t.const_int(na as u64, false),
            "nok",
        )
        .unwrap();
    let ok = builder.build_and(notclick, nok, "ok").unwrap();
    let bmask = ctx.append_basic_block(f, "kmask");
    builder.build_conditional_branch(ok, bmask, bno).unwrap();
    builder.position_at_end(bmask);
    let sh = builder
        .build_int_add(n, i32t.const_int(16, false), "ksh")
        .unwrap();
    let bit = builder
        .build_and(
            builder.build_right_shift(w, sh, false, "km").unwrap(),
            i32t.const_int(1, false),
            "kbit",
        )
        .unwrap();
    let takes = builder
        .build_int_compare(IntPredicate::NE, bit, zero, "takes")
        .unwrap();
    let mut next = ctx.append_basic_block(f, "atom");
    builder.build_conditional_branch(takes, next, bno).unwrap();
    // Each atom j < n must be a float (its value goes to floats[j]), or, for a box whose kinds allow it, a symbol
    // the plan's table names (its id as floats[j]'s value); the header gets each atom's kind (`QTarget::
    // host_sym_header` with id 0: a GUI target's arm is chosen by the kinds, never by a symbol).
    let atoms = f.get_nth_param(3).unwrap().into_pointer_value();
    builder.position_at_end(next);
    let allowed = kinds_tab.map(|g| {
        // SAFETY (of the IR): idx < count, the word's check.
        let kp = unsafe {
            builder.build_in_bounds_gep(
                i32t.array_type(count as u32),
                g.as_pointer_value(),
                &[zero, idx],
                "kindp",
            )
        }
        .unwrap();
        builder
            .build_load(i32t, kp, "kinds")
            .unwrap()
            .into_int_value()
    });
    let hdr = hdrp.inspect(|p| {
        builder.build_store(*p, n).unwrap();
    });
    for j in 0..na {
        builder.position_at_end(next);
        let jv = i32t.const_int(j as u64, false);
        let bty = ctx.append_basic_block(f, "atype");
        let bcp = ctx.append_basic_block(f, "acopy");
        next = ctx.append_basic_block(f, "atom");
        let inn = builder
            .build_int_compare(IntPredicate::ULT, jv, n, "inn")
            .unwrap();
        builder.build_conditional_branch(inn, bty, next).unwrap();
        builder.position_at_end(bty);
        // SAFETY (of the IR): j < n, the host's array of n atoms.
        let ap = unsafe { builder.build_in_bounds_gep(atom_ty, atoms, &[jv], "ap") }.unwrap();
        let tp = builder.build_struct_gep(atom_ty, ap, 0, "atp").unwrap();
        let ty = builder
            .build_load(i32t, tp, "aty")
            .unwrap()
            .into_int_value();
        let isf = builder
            .build_int_compare(IntPredicate::EQ, ty, i32t.const_int(1, false), "isf")
            .unwrap();
        // SAFETY (of the IR): j < N, the array's length.
        let dp = unsafe { builder.build_in_bounds_gep(f32t, buf, &[jv], "fp") }.unwrap();
        let or_hdr = |bits: u64| {
            if let Some(p) = hdr {
                let h = builder.build_load(i32t, p, "h").unwrap().into_int_value();
                let h = builder
                    .build_or(h, i32t.const_int(bits << (8 + 2 * j), false), "h1")
                    .unwrap();
                builder.build_store(p, h).unwrap();
            }
        };
        let Some(allowed) = allowed else {
            builder.build_conditional_branch(isf, bcp, bno).unwrap();
            builder.position_at_end(bcp);
            let fp = builder.build_struct_gep(atom_ty, ap, 1, "afp").unwrap();
            let v = builder.build_load(f32t, fp, "av").unwrap();
            builder.build_store(dp, v).unwrap();
            builder.build_unconditional_branch(next).unwrap();
            continue;
        };
        // the kind the box allows: `allowed & ty` (1 a float, 2 a symbol; any other type is refused)
        let bfl = ctx.append_basic_block(f, "afloat");
        let bsym = ctx.append_basic_block(f, "asym");
        let ok = builder
            .build_int_compare(
                IntPredicate::NE,
                builder.build_and(allowed, ty, "aok").unwrap(),
                zero,
                "aallow",
            )
            .unwrap();
        let small = builder
            .build_int_compare(IntPredicate::ULE, ty, i32t.const_int(2, false), "akind")
            .unwrap();
        let ok = builder.build_and(ok, small, "atake").unwrap();
        builder.build_conditional_branch(ok, bcp, bno).unwrap();
        builder.position_at_end(bcp);
        builder.build_conditional_branch(isf, bfl, bsym).unwrap();
        builder.position_at_end(bfl);
        let fp = builder.build_struct_gep(atom_ty, ap, 1, "afp").unwrap();
        let v = builder.build_load(f32t, fp, "av").unwrap();
        builder.build_store(dp, v).unwrap();
        or_hdr(1);
        builder.build_unconditional_branch(next).unwrap();
        builder.position_at_end(bsym);
        match symid {
            // a symbol the plan's table names, else refused (until the run-time symbol pool)
            Some(look) => {
                let bsk = ctx.append_basic_block(f, "asymid");
                let spp = builder.build_struct_gep(atom_ty, ap, 2, "asp").unwrap();
                let s = builder.build_load(ptrt, spp, "as").unwrap();
                let id = builder
                    .build_call(look, &[s.into()], "sid")
                    .unwrap()
                    .try_as_basic_value()
                    .basic()
                    .unwrap()
                    .into_int_value();
                let known = builder
                    .build_int_compare(IntPredicate::SGE, id, zero, "known")
                    .unwrap();
                builder.build_conditional_branch(known, bsk, bno).unwrap();
                builder.position_at_end(bsk);
                let v = builder
                    .build_unsigned_int_to_float(id, f32t, "sidf")
                    .unwrap();
                builder.build_store(dp, v).unwrap();
                or_hdr(2);
                builder.build_unconditional_branch(next).unwrap();
            }
            None => {
                builder.build_unconditional_branch(bno).unwrap();
            }
        }
    }
    builder.position_at_end(next);
    if let Some(rng) = rng {
        // The clip of float 0 (a box that takes a float takes one: n is 1 here or the bang's 0).
        let bclip = ctx.append_basic_block(f, "clip");
        let bpush = ctx.append_basic_block(f, "push");
        let has = builder
            .build_int_compare(IntPredicate::NE, n, zero, "hasf")
            .unwrap();
        builder.build_conditional_branch(has, bclip, bpush).unwrap();
        builder.position_at_end(bclip);
        let bound = |k: u64, nm: &str| {
            // SAFETY (of the IR): idx < count (the word's check) and k < 2.
            let p = unsafe {
                builder
                    .build_in_bounds_gep(
                        rng_ty,
                        rng.as_pointer_value(),
                        &[zero, idx, i32t.const_int(k, false)],
                        nm,
                    )
                    .unwrap()
            };
            builder.build_load(f32t, p, nm).unwrap().into_float_value()
        };
        let lo = bound(0, "lo");
        let hi = bound(1, "hi");
        let v = builder
            .build_load(f32t, buf, "v")
            .unwrap()
            .into_float_value();
        // a radio: Pd's `(int)f`, then the cell clip in integers (`radio_fout`)
        let trunc = builder
            .build_int_compare(
                IntPredicate::NE,
                builder
                    .build_and(w, i32t.const_int(GUI_WORD_TRUNC as u64, false), "wtr")
                    .unwrap(),
                zero,
                "istrunc",
            )
            .unwrap();
        let sat = module
            .get_function("llvm.fptosi.sat.i32.f32")
            .unwrap_or_else(|| {
                let ty = i32t.fn_type(&[f32t.into()], false);
                module.add_function("llvm.fptosi.sat.i32.f32", ty, None)
            });
        let iv = builder
            .build_call(sat, &[v.into()], "iv")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap()
            .into_int_value();
        let ilo = builder.build_float_to_signed_int(lo, i32t, "ilo").unwrap();
        let ihi = builder.build_float_to_signed_int(hi, i32t, "ihi").unwrap();
        let below = builder
            .build_int_compare(IntPredicate::SLT, iv, ilo, "ibelow")
            .unwrap();
        let i1 = builder
            .build_select(below, ilo, iv, "i1")
            .unwrap()
            .into_int_value();
        let above = builder
            .build_int_compare(IntPredicate::SGT, i1, ihi, "iabove")
            .unwrap();
        let i2 = builder
            .build_select(above, ihi, i1, "i2")
            .unwrap()
            .into_int_value();
        let cell = builder.build_signed_int_to_float(i2, f32t, "cell").unwrap();
        // a slider: min..max, either order (the range holds lo <= hi)
        let fb = builder
            .build_float_compare(inkwell::FloatPredicate::OLT, v, lo, "fbelow")
            .unwrap();
        let v1 = builder
            .build_select(fb, lo, v, "v1")
            .unwrap()
            .into_float_value();
        let fa = builder
            .build_float_compare(inkwell::FloatPredicate::OGT, v1, hi, "fabove")
            .unwrap();
        let v2 = builder
            .build_select(fa, hi, v1, "v2")
            .unwrap()
            .into_float_value();
        let out = builder.build_select(trunc, cell, v2, "vclip").unwrap();
        builder.build_store(buf, out).unwrap();
        builder.build_unconditional_branch(bpush).unwrap();
        builder.position_at_end(bpush);
    }
    let h = hdr.map(|p| builder.build_load(i32t, p, "hdr").unwrap().into_int_value());
    queue(f, w, buf, n, h);

    // pdlang_box_click
    let cty = i32t.fn_type(&[ptrt.into(), i32t.into(), f64t.into()], false);
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_box_click"),
        cty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(f, "entry");
    let bno = ctx.append_basic_block(f, "refuse");
    builder.position_at_end(bno);
    builder.build_return(Some(&zero)).unwrap();
    builder.position_at_end(entry);
    let buf = builder
        .build_array_alloca(f32t, i32t.const_int(na as u64, false), "floats")
        .unwrap();
    let idx = f.get_nth_param(1).unwrap().into_int_value();
    let w = word(f, idx, bno);
    let isclick = builder
        .build_int_compare(
            IntPredicate::NE,
            builder
                .build_and(w, i32t.const_int(GUI_WORD_CLICK as u64, false), "wclick")
                .unwrap(),
            zero,
            "isclick",
        )
        .unwrap();
    let bq = ctx.append_basic_block(f, "click");
    builder.build_conditional_branch(isclick, bq, bno).unwrap();
    builder.position_at_end(bq);
    queue(f, w, buf, zero, None);
}

/// `-fhost-gui`'s two input entry points for a plan with no input entry: `int32_t pdlang_gui_input(void *ctx,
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
