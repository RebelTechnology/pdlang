//! A control `tabwrite` and `tabread` over a patch table on the hvcc-mode run-time queue: the table's points live in
//! queue cells, written by hvcc's `cTabwrite` rules (the index inlet takes a float `f >= 0` below the size; inlet 0
//! stores at the current index) and read through libs/pd/tabread.pd's clamp. The probes are
//! the `hvctl-hq229*` and `hvctl-hq230*` rows of `tests/cases/hvctl.mk` (exact vs hvcc's own C).

use super::build_queue::{bq_hv_mtab_init, HV_TABWRITE_Q_REFUSAL};
use super::hvcc_test::parse_patch_file;
use super::qsim::HV_TABWRITE_SET_REFUSAL;
use super::*;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses")
}

/// Nodes: 0 `table tq N`, 1 `r wv`, 2 `r wi`, 3 `r rd`, 4 `tabwrite tq`, 5 `tabread tq`, 6 `print R`.
fn body(table: &str) -> String {
    format!(
        "#X obj 0 0 {};\n#X obj 0 0 r wv @hv_param -100 100 0;\n#X obj 0 0 r wi @hv_param -100 100 0;\n\
         #X obj 0 0 r rd @hv_param -100 100 0;\n#X obj 0 0 tabwrite tq;\n#X obj 0 0 tabread tq;\n\
         #X obj 0 0 print R;\n#X connect 1 0 4 0;\n#X connect 2 0 4 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 0 6 0;\n",
        table
    )
}

fn plan(b: &str) -> QueuePlan {
    build_queue(&pp(b)).expect("lowered")
}

fn send(name: &str, f: f32) -> HostEvent {
    Ok((hv_hash_str(name), 0.0, vec![f]))
}

/// The floats the reference machine prints for a host event list.
fn prints(q: &QueuePlan, ev: &[HostEvent]) -> Vec<f32> {
    q.run_host(48000.0, ev)
        .0
        .into_iter()
        .map(|(_, _, v)| match v.as_slice() {
            [TVal::F(x)] => *x,
            other => panic!("not one float: {:?}", other),
        })
        .collect()
}

/// The plan holds the table's points in queue cells (zeros here), not as a read-only table.
#[test]
fn plan_holds_the_tables_cells() {
    let q = plan(&body("table tq 8"));
    assert_eq!(q.mtabs.len(), 1);
    let (name, base, len) = q.mtabs[0].clone();
    assert_eq!((name.as_str(), len), ("tq", 8));
    assert!(q.cells[base as usize..(base + len) as usize]
        .iter()
        .all(|c| *c == 0.0));
    assert!(q.tables.is_empty(), "no read-only copy: {:?}", q.tables);
}

/// A table declared with data starts from it; a read of an index nothing wrote gives it.
#[test]
fn declared_data_is_the_start() {
    let t = "#N canvas 0 22 450 278 (subpatch) 0;\n#X array tq 3 float 3;\n#A 0 1.5 2.5 3.5;\n\
             #X coords 0 1 3 -1 200 140 1;\n#X restore 0 0 graph;\n";
    let b = body("table zz 1").replacen("#X obj 0 0 table zz 1;\n", t, 1);
    let q = plan(&b);
    let (_, base, len) = q.mtabs[0].clone();
    assert_eq!(
        q.cells[base as usize..(base + len) as usize],
        [1.5, 2.5, 3.5]
    );
    let ev = vec![send("rd", 2.0), Err(8)];
    assert_eq!(prints(&q, &ev), vec![3.5]);
}

/// Write then read the same index, a second index, an overwrite, and the last index.
#[test]
fn write_then_read() {
    let q = plan(&body("table tq 8"));
    let ev = vec![
        send("wi", 3.0),
        send("wv", 42.0),
        send("rd", 3.0),
        send("wi", 7.0),
        send("wv", 9.0),
        send("wv", 10.0),
        send("rd", 7.0),
        send("rd", 3.0),
        send("rd", 4.0),
        Err(8),
    ];
    assert_eq!(prints(&q, &ev), vec![42.0, 10.0, 42.0, 0.0]);
}

/// An index past the end, a negative one and a NaN-free fraction: the write index changes only for `0 <= f < size`
/// and truncates; a read clamps (tabread.pd's `max 0` / `min`).
#[test]
fn index_rules() {
    let q = plan(&body("table tq 4"));
    let ev = vec![
        send("wi", 2.7),
        send("wv", 6.0),
        send("wi", 4.0),
        send("wv", 7.0),
        send("wi", -1.0),
        send("wv", 8.0),
        send("rd", 2.0),
        send("rd", 9.0),
        send("rd", -3.0),
        send("rd", 0.0),
        Err(8),
    ];
    assert_eq!(prints(&q, &ev), vec![8.0, 0.0, 0.0, 0.0]);
}

/// A table of one point.
#[test]
fn table_of_one_point() {
    let q = plan(&body("table tq 1"));
    let ev = vec![send("wi", 1.0), send("wv", 3.0), send("rd", 5.0), Err(8)];
    assert_eq!(prints(&q, &ev), vec![3.0]);
}

/// `set` of the writer's own table is a no-op; another table is refused with its text.
#[test]
fn set_own_table_noop_other_refused() {
    let own = format!(
        "{}#X msg 0 0 set tq;\n#X obj 0 0 r st @hv_param 0 1 0;\n#X connect 8 0 7 0;\n#X connect 7 0 4 0;\n",
        body("table tq 4")
    );
    let q = plan(&own);
    let ev = vec![
        send("wi", 2.0),
        send("st", 1.0),
        send("wv", 7.0),
        send("rd", 2.0),
        Err(8),
    ];
    assert_eq!(prints(&q, &ev), vec![7.0]);
    let other = format!(
        "{}#X obj 0 0 table tz 4;\n#X msg 0 0 set tz;\n#X obj 0 0 r st @hv_param 0 1 0;\n\
         #X connect 9 0 8 0;\n#X connect 8 0 4 0;\n",
        body("table tq 4")
    );
    let e = build_queue(&pp(&other)).expect_err("refused");
    assert!(e.text().contains(HV_TABWRITE_SET_REFUSAL), "{}", e);
}

/// Each shape the queue leaves refused names its cause under [`HV_TABWRITE_Q_REFUSAL`].
#[test]
fn refused_shapes_name_their_cause() {
    let cases: [(&str, &str); 6] = [
        // a table the patch does not declare
        (
            "#X obj 0 0 tabwrite nope;\n#X obj 0 0 table tq 4;\n",
            "`nope` is not a table of the patch",
        ),
        // a table with no points
        (
            "#X obj 0 0 table tq;\n#X obj 0 0 tabwrite tq;\n",
            "`tq` has no points",
        ),
        // a table the host can also write
        (
            "#X obj 0 0 table tq 4 @hv_table;\n#X obj 0 0 tabwrite tq;\n",
            "an `@hv_table`",
        ),
        // no table name
        (
            "#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite;\n",
            "it names no table",
        ),
        // two arguments
        (
            "#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite tq tq;\n",
            "not one plain table name",
        ),
        // a signal writer in the same patch
        (
            "#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite tq;\n#X obj 0 0 tabwrite~ tq;\n",
            "also has a `tabwrite~`",
        ),
    ];
    for (b, why) in cases {
        let e = bq_hv_mtab_init(&pp(b)).expect_err(b);
        assert!(e.text().contains(HV_TABWRITE_Q_REFUSAL), "{}: {}", b, e);
        assert!(e.text().contains(why), "{}: {}", b, e);
    }
}

/// A writer inside a sub-patch of a table the top patch declares is lowered: the name is the table's one key whichever
/// canvas holds the box.
#[test]
fn writer_in_a_sub_patch_is_lowered() {
    let b = "#X obj 0 0 table tq 4;\n#N canvas 0 22 450 278 sub 0;\n#X obj 0 0 tabwrite tq;\n\
             #X restore 0 0 pd sub;\n";
    let m = bq_hv_mtab_init(&pp(b)).expect("lowered");
    assert_eq!(m.get("tq").map(|v| v.len()), Some(4));
}

/// A sub-patch holding the table, its writer and its reader is one canvas: lowered.
#[test]
fn table_and_writer_in_one_sub_patch_are_lowered() {
    let b = "#N canvas 0 22 450 278 sub 0;\n#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite tq;\n\
             #X obj 0 0 tabread tq;\n#X restore 0 0 pd sub;\n";
    let m = bq_hv_mtab_init(&pp(b)).expect("lowered");
    assert_eq!(m.get("tq").map(|v| v.len()), Some(4));
}

/// A `tabread` of the table in another canvas than the table and its writer is lowered.
#[test]
fn reader_in_another_canvas_is_lowered() {
    let b = "#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite tq;\n#N canvas 0 22 450 278 sub 0;\n\
             #X obj 0 0 tabread tq;\n#X restore 0 0 pd sub;\n";
    let m = bq_hv_mtab_init(&pp(b)).expect("lowered");
    assert_eq!(m.get("tq").map(|v| v.len()), Some(4));
}

/// A table declared twice (here one `table tq` in each of two sub-patches, as a plain-named `table` inside an
/// abstraction used twice would be) has no one name to key its cells by: refused by name, from `table_defs`.
#[test]
fn table_declared_twice_is_refused() {
    let b = "#N canvas 0 22 450 278 s1 0;\n#X obj 0 0 table tq 4;\n#X obj 0 0 tabwrite tq;\n\
             #X restore 0 0 pd s1;\n#N canvas 0 22 450 278 s2 0;\n#X obj 0 0 table tq 4;\n\
             #X restore 0 0 pd s2;\n";
    let e = bq_hv_mtab_init(&pp(b)).expect_err("refused");
    assert!(
        e.text().contains("a second table of the same name"),
        "{}",
        e
    );
    assert!(e.text().contains("`tq`"), "{}", e);
}

/// A name still holding a `$` after the load (a patch parsed without the abstraction loader) is refused.
#[test]
fn unresolved_dollar_name_is_refused() {
    let b = "#X obj 0 0 table \\$0-t 4;\n#X obj 0 0 tabwrite \\$0-t;\n";
    let e = bq_hv_mtab_init(&pp(b)).expect_err("refused");
    assert!(e.text().contains(HV_TABWRITE_Q_REFUSAL), "{}", e);
    assert!(
        e.text().contains("holds a `$` the load did not resolve"),
        "{}",
        e
    );
}

/// Shapes inside a sub-patch keep the top-level refusals: an `@hv_table`, no points, a `tabwrite~` in the patch.
#[test]
fn sub_patch_shapes_keep_their_refusals() {
    let sub = |decl: &str, extra: &str| {
        format!(
            "#N canvas 0 22 450 278 sub 0;\n#X obj 0 0 {};\n#X obj 0 0 tabwrite tq;\n{}#X restore 0 0 pd sub;\n",
            decl, extra
        )
    };
    let cases: [(String, &str); 3] = [
        (sub("table tq 4 @hv_table", ""), "an `@hv_table`"),
        (sub("table tq", ""), "`tq` has no points"),
        (
            sub("table tq 4", "#X obj 0 0 tabwrite~ tq;\n"),
            "also has a `tabwrite~`",
        ),
    ];
    for (b, why) in cases {
        let e = bq_hv_mtab_init(&pp(&b)).expect_err(&b);
        assert!(e.text().contains(HV_TABWRITE_Q_REFUSAL), "{}: {}", b, e);
        assert!(e.text().contains(why), "{}: {}", b, e);
    }
}

fn load_probe(name: &str) -> Patch {
    let path = format!(
        "{}/crates/pdlang-control/testdata/hvtabqabs/probes/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        name
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    super::hvcc_test::load_patch_file(&path, &text).expect("loads")
}

/// A `table $0-t` of an abstraction instance: the plan holds its cells under the instance's resolved name, and a write
/// then a read on the reference machine goes through them.
#[test]
fn abstraction_table_cells_write_then_read() {
    let q = build_queue(&load_probe("hq230a_write_read.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    let (name, base, len) = q.mtabs[0].clone();
    assert!(!name.contains('$') && name.ends_with("-t"), "{}", name);
    assert_eq!(len, 8);
    assert!(q.cells[base as usize..(base + len) as usize]
        .iter()
        .all(|c| *c == 0.0));
    let ev = vec![
        send("rd", 3.0),
        send("wi", 3.0),
        send("wv", 42.0),
        send("rd", 3.0),
        Err(8),
    ];
    assert_eq!(prints(&q, &ev), vec![0.0, 42.0]);
}

/// Two instances of the abstraction own two tables (two names, two cell ranges) that do not share a write.
#[test]
fn two_abstraction_instances_keep_independent_cells() {
    let q = build_queue(&load_probe("hq230e_two_instances.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 2);
    let (a, abase, alen) = q.mtabs[0].clone();
    let (b, bbase, blen) = q.mtabs[1].clone();
    assert_ne!(a, b);
    assert!(
        abase + alen <= bbase || bbase + blen <= abase,
        "ranges overlap"
    );
    let ev = vec![
        send("wi", 2.0),
        send("wa", 5.0),
        send("wb", 7.0),
        send("rd", 2.0),
        send("wa", 11.0),
        send("rd", 2.0),
        Err(8),
    ];
    // RA, RB per read
    assert_eq!(prints(&q, &ev), vec![5.0, 7.0, 11.0, 7.0]);
}

/// The table is declared in the top patch and written by an abstraction (`tabwrite $1` with the argument `tq`): lowered.
#[test]
fn table_split_from_its_abstraction_writer_is_lowered() {
    let q = build_queue(&load_probe("hq230f_split_refused.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    assert_eq!(q.mtabs[0].0, "tq");
}

/// The host events of the hq230g_a / b / d / e rows (write at an index, read it back, overwrite, a second index):
/// the golden of each, in `prints` order, is `SHAPE_READS`.
fn shape_events() -> Vec<HostEvent> {
    vec![
        send("rd", 3.0),
        send("wi", 3.0),
        send("wv", 42.0),
        send("rd", 3.0),
        send("rd", 1.0),
        send("wv", 7.0),
        send("wi", 1.0),
        send("wv", -9.0),
        send("rd", 3.0),
        send("rd", 1.0),
        send("rd", 0.0),
        Err(8),
    ]
}

const SHAPE_READS: [f32; 6] = [0.0, 42.0, 0.0, 7.0, -9.0, 0.0];

/// Shape (a): the top patch declares `table tq 4`, a `pd sub` holds the `tabwrite` and the `tabread`.
#[test]
fn shape_a_top_table_sub_patch_accesses() {
    let q = build_queue(&load_probe("hq230g_a_top_table_sub_access.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    assert_eq!(q.mtabs[0].0, "tq");
    assert_eq!(prints(&q, &shape_events()), SHAPE_READS);
}

/// Shape (b): `table $0-t $1` in an abstraction's top canvas, the accesses in its `pd sub` (poly.pd's shape).
#[test]
fn shape_b_abstraction_table_sub_patch_accesses() {
    let q = build_queue(&load_probe("hq230g_b_abs_table_sub_access.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    let (name, _, len) = q.mtabs[0].clone();
    assert!(!name.contains('$') && name.ends_with("-t"), "{}", name);
    assert_eq!(len, 4);
    assert_eq!(prints(&q, &shape_events()), SHAPE_READS);
}

/// Shape (c): poly.pd's nesting: `pd on` writes the table, `pd off` reads it and writes the value + 100 back.
#[test]
fn shape_c_two_sub_patches_one_writes_one_reads_and_writes() {
    let q = build_queue(&load_probe("hq230g_c_two_subs.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    let ev = vec![
        send("rd", 2.0),
        send("wi", 2.0),
        send("wv", 5.0),
        send("rd", 2.0),
        send("rd", 2.0),
        send("rd", 1.0),
        send("wi", 1.0),
        send("wv", -20.0),
        send("rd", 1.0),
        send("rd", 1.0),
        send("rd", 3.0),
        send("rd", 3.0),
        Err(8),
    ];
    assert_eq!(
        prints(&q, &ev),
        vec![0.0, 5.0, 105.0, 0.0, -20.0, 80.0, 0.0, 100.0]
    );
}

/// Shape (d): the top patch declares `tq` and reads it, an abstraction writes it (`tabwrite $1`, argument `tq`).
#[test]
fn shape_d_top_table_abstraction_writer() {
    let q = build_queue(&load_probe("hq230g_d_abs_writer.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    assert_eq!(q.mtabs[0].0, "tq");
    assert_eq!(prints(&q, &shape_events()), SHAPE_READS);
}

/// Shape (e): the top patch declares `tq` and writes it, a `pd sub` reads it.
#[test]
fn shape_e_top_writer_sub_patch_reader() {
    let q = build_queue(&load_probe("hq230g_e_top_write_sub_read.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 1);
    assert_eq!(prints(&q, &shape_events()), SHAPE_READS);
}

/// Two instances of an abstraction whose `$0-` table is written and read in its `pd sub` keep independent cells.
#[test]
fn two_instances_with_sub_patch_accesses_keep_independent_cells() {
    let q = build_queue(&load_probe("hq230g_f_two_instances_sub.pd")).expect("lowered");
    assert_eq!(q.mtabs.len(), 2);
    let (a, abase, alen) = q.mtabs[0].clone();
    let (b, bbase, blen) = q.mtabs[1].clone();
    assert_ne!(a, b);
    assert!(
        abase + alen <= bbase || bbase + blen <= abase,
        "ranges overlap"
    );
    let ev = vec![
        send("wi", 2.0),
        send("wa", 5.0),
        send("wb", 7.0),
        send("rd", 2.0),
        send("rd", 0.0),
        send("wa", 11.0),
        send("rd", 2.0),
        Err(8),
    ];
    // RA, RB per read
    assert_eq!(prints(&q, &ev), vec![5.0, 7.0, 0.0, 0.0, 11.0, 7.0]);
}
