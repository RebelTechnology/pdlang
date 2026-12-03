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
        Ok(t) => emit_box_entry_points(ctx, module, builder, &t),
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

#[cfg(test)]
#[path = "hostgui_tests.rs"]
mod hostgui_tests;
