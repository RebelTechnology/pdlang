//! A list into a C external of a `listsends` entry on the run-time queue (`ext_q.rs`, docs/DESIGN-externals.md 2.11,
//! *Lists: the design*, "Its consumers"): the method a list resolves to, the arms per (outlet, length) of its call,
//! run on the reference machine with a scripted external (no C), and the refusals. The classes are ELSE's descriptors
//! of `unmerge`, `delace`, `routeall`, `loop`, `fold`, `ceil`, `quantizer`, `op` and `slice` under fixture names (no other test
//! registers them); the renders against libpd running ELSE's C are the `pel_ll_*` rows of the externals repository's
//! `else` family.

use super::super::*;
use super::{
    box_heaps, list_arm_shapes, list_rule_of, resolve_ext_msg, PD_EXT_LIST_ARM_REFUSAL,
    PD_EXT_LIST_RUNTIME_REFUSAL, PD_EXT_LONG_LIST_REFUSAL,
};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";

/// The header lines every fixture shares, for the class `name`.
fn head(name: &str) -> String {
    format!(
        "format             13\n\
         class              {name}\n\
         setup              {name}_setup\n\
         library            fixture  pdlang unit tests, no C source\n\
         pd                 0.56-5 f009fd8d  extrt 1\n\
         creation           A_GIMME\n\
         heap_msg           0\n\
         clocks             0\n\
         alloc_in_perform   no\n\
         emits_from_perform no\n"
    )
}

/// The fixtures: (class, the lines past [`head`]), each the lines of ELSE's descriptor of the class its comment names.
const CLASSES: [(&str, &str); 9] = [
    // `slice`: a list cut in two at its count, creation atom 0 or the float of inlet 1
    (
        "pfxlqslice",
        "inlets             c c:float\n\
         outlets            c:list1 c:list1\n\
         methods            list\n\
         size               72\n\
         heap_ctor          const 0\n\
         variadic           none\n\
         sends              list=0:1,1:1\n\
         listsends          list=split:0:1\n",
    ),
    // `op`: max(L, k) atoms out, k its right operand's length (its methods past `float` and `list` but `+` left out)
    (
        "pfxlqop",
        "inlets             c c\n\
         outlets            c:list1\n\
         methods            float list +()\n\
         size               104\n\
         heap_ctor          const 32\n\
         variadic           none\n\
         proxy_inlets       1=op\\x20proxy:float,list\n\
         sends              float=0:1 list=0:1 +=none 1:float=none 1:list=none\n\
         listsends          float=widest:0 list=widest:0\n\
         msgheap            list count * 16 + 32 peak\n",
    ),
    // `quantizer`: its empty list sends the empty list
    (
        "pfxlqquantizer",
        "inlets             c c:float\n\
         outlets            c:list1\n\
         methods            list mode(f)\n\
         size               64\n\
         heap_ctor          const 0\n\
         variadic           none\n\
         sends              list=0:1 mode=none\n\
         listsends          list=each:0@0=0:0\n",
    ),
    // `unmerge`: its rows of 3 outlets past the first (the other rows left out)
    (
        "pfxlqunmerge",
        "inlets             c c:float\n\
         outlets            c:list1 c:anything c:anything\n\
         methods            list anything\n\
         size               72\n\
         heap_ctor          const 32\n\
         variadic           none\n\
         sends              list=0:1,1:1,2:1 anything=0:1,1:1,2:1\n\
         letvalues          arg0=<3\n\
         letshapes          arg0=3..<4 in c c:float out c:list1 c:anything c:anything c:anything heap 32 sends \
         list=0:1,1:1,2:1,3:1 anything=0:1,1:1,2:1,3:1\n\
         listsends          list=groups:1:1\n",
    ),
    // `delace`: its row of 3 outlets
    (
        "pfxlqdelace",
        "inlets             c\n\
         outlets            c:list1 c:anything\n\
         methods            list\n\
         size               72\n\
         heap_ctor          const 16\n\
         variadic           none\n\
         sends              list=0:1,1:1\n\
         letvalues          arg0=<3\n\
         letshapes          arg0=3..<4 in c out c:list1 c:anything c:anything heap 32 sends list=0:1,1:1,2:1\n\
         listsends          list=deal\n",
    ),
    // `routeall`
    (
        "pfxlqrouteall",
        "inlets             c c:float\n\
         outlets            c:anything c:list1\n\
         methods            list anything\n\
         size               96\n\
         heap_ctor          const 32\n\
         variadic           table [-] in c c:float out c:anything c:list1 ; [1] in c c:float out c:anything \
         c:list1 ; [1 2] in c c:float out c:anything c:anything c:anything ; [1 2 3] in c c:float out c:anything \
         c:anything c:anything c:anything\n\
         sends              list=0:1,1:1 anything=0:1,1:1\n\
         listsends          list=one:0|1|2|3\n",
    ),
    // `loop`: no `listsends` line (its counts are its values')
    (
        "pfxlqloop",
        "inlets             c c:set\n\
         outlets            c:list1\n\
         methods            list pause() continue() offset(F) step(F) set(g) range(g)\n\
         size               112\n\
         heap_ctor          const 0\n\
         variadic           none\n\
         sends              list=0:1 pause=none continue=none offset=none step=none set=none range=none\n",
    ),
    // `fold`: its empty list sends one float
    (
        "pfxlqfold",
        "inlets             c c:float c:float\n\
         outlets            c:list1\n\
         methods            list set(F)\n\
         size               72\n\
         heap_ctor          const 0\n\
         variadic           none\n\
         sends              list=0:1 set=none\n\
         listsends          list=each:0@0=0:1\n",
    ),
    // `ceil`
    (
        "pfxlqceil",
        "inlets             c\n\
         outlets            c:list1\n\
         methods            list\n\
         size               40\n\
         heap_ctor          const 0\n\
         variadic           none\n\
         sends              list=0:1\n\
         listsends          list=each:0\n",
    ),
];

/// Register the fixtures (once per process) from a directory of their own.
fn load() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_listsends_q_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        for (name, body) in CLASSES {
            std::fs::write(
                d.join(format!("{}.desc", name)),
                format!("{}{}", head(name), body),
            )
            .expect("write");
        }
        let names: Vec<&str> = CLASSES.iter().map(|(n, _)| *n).collect();
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &names).expect("loads");
    });
}

fn class(name: &str) -> &'static ExtClass {
    load();
    crate::control::ext_class(name).expect("a fixture")
}

fn nums(v: &[f64]) -> Vec<Arg> {
    v.iter().map(|x| Arg::Num(*x)).collect()
}

/// `[loadbang] -> [msg] -> [obj]` (box 2), a `[print o<k>]` on each of `outs` outlets, and the extra `rest` records
/// (their boxes from 3 + `outs`).
fn rig(obj: &str, msg: &str, outs: usize, rest: &str) -> Patch {
    load();
    let mut s = format!(
        "{}#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        H, msg, obj
    );
    for k in 0..outs {
        s.push_str(&format!(
            "#X obj 0 0 print o{};\n#X connect 2 {} {} 0;\n",
            k,
            k,
            3 + k
        ));
    }
    s.push_str(rest);
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).expect("parses");
    p.compat = CompatMode::Libpd;
    p
}

fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    ControlPlan::build(&desugar_gui(p))
        .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
}

/// The (outlet, floats) of the arms of every external call in the first target's body.
fn arms_of(q: &QueuePlan) -> Vec<Vec<(usize, u32)>> {
    q.targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::ExtCall { arms, .. } => {
                Some(arms.iter().map(|a| (a.outlet.index(), a.nfloats)).collect())
            }
            _ => None,
        })
        .collect()
}

/// An external that answers every call with the messages it holds, (outlet, floats).
struct Script(Vec<(u32, Vec<f32>)>);

impl ExtHost for Script {
    fn call(&mut self, _inst: u32, _method: u32, _args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.0.clone()
    }
}

/// The prints `label: atoms` of the reference machine over one block, the external answering with `sent`.
fn prints(q: &QueuePlan, sent: Vec<(u32, Vec<f32>)>) -> Vec<String> {
    q.run_ext(48000.0, 64, &mut Script(sent))
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn list(fs: &[f32]) -> Vec<QAtom> {
    fs.iter().map(|x| QAtom::F(QV::K(*x))).collect()
}

/// `[1 2 3(` into `unmerge 3` resolves to its list method, and into `loop` (no `listsends` line) is refused with the
/// long-list text, as is a list into a class whose line has no entry for the method.
#[test]
fn a_list_resolves_for_a_class_of_an_entry_and_is_refused_without_one() {
    let u = class("pfxlqunmerge");
    let r = resolve_ext_msg(u, &nums(&[3.0]), &list(&[1.0, 2.0, 3.0])).expect("built");
    assert_eq!(
        r.map(|(m, a)| (m, a.len())),
        Some((3, 3)),
        "the list method, three floats"
    );
    let l = class("pfxlqloop");
    assert_eq!(
        resolve_ext_msg(l, &[], &list(&[0.0, 3.0])),
        Err(PD_EXT_LONG_LIST_REFUSAL)
    );
    // a float (a list of one) and a bang still resolve for both
    assert!(resolve_ext_msg(l, &[], &list(&[2.0])).is_ok());
    assert!(resolve_ext_msg(l, &[], &[QAtom::Bang]).is_ok());
}

/// The arms of `unmerge 3` given 5 floats (outlet 3 two, outlets 2, 1, 0 one each, in that order) and what the
/// reference machine runs when the external sends them: every outlet's message reaches its print.
#[test]
fn unmerge_3_given_5_floats_has_an_arm_per_group() {
    let p = rig("pfxlqunmerge 3", "1 2 3 4 5", 4, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(3, 2), (2, 1), (1, 1), (0, 1)]]);
    let sent = vec![
        (3, vec![4.0, 5.0]),
        (2, vec![3.0]),
        (1, vec![2.0]),
        (0, vec![1.0]),
    ];
    assert_eq!(prints(&q, sent), vec!["o3: 4 5", "o2: 3", "o1: 2", "o0: 1"]);
    // a message of a length no arm has is dropped (an outlet's arm is the length the rule gives), the first drop of
    // the instance posted, as the runtime posts it (`ext-outlet-shape`)
    assert_eq!(
        prints(&q, vec![(3, vec![4.0]), (0, vec![1.0, 2.0])]),
        vec![
            "pdlang_post: pdlang: pfxlqunmerge outlet 3 emitted a message of an undeclared shape, dropped"
        ]
    );
}

/// The arms of `delace 3` given 4 floats: outlet 2 one, outlets 1 and 0 two; an outlet that is not connected has none.
#[test]
fn delace_3_given_4_floats_deals_them() {
    let p = rig("pfxlqdelace 3", "1 2 3 4", 3, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(2, 1), (1, 2), (0, 2)]]);
    assert_eq!(
        prints(
            &q,
            vec![(2, vec![3.0]), (1, vec![2.0, 4.0]), (0, vec![1.0, 3.0])]
        ),
        vec!["o2: 3", "o1: 2 4", "o0: 1 3"]
    );
    let p = rig("pfxlqdelace 3", "1 2 3 4", 1, "");
    assert_eq!(arms_of(&queue(&p).expect("lowers")), vec![vec![(0, 2)]]);
}

/// `routeall 1 2` given 3 floats: three floats on each of its three outlets (its `variadic table` row's), one of which
/// a call sends. The box itself is refused by its creation atoms (the row's lets are not the lines'), before any list.
#[test]
fn routeall_1_2_given_3_floats_has_three_alternatives() {
    let c = class("pfxlqrouteall");
    let args = nums(&[1.0, 2.0]);
    let rule = list_rule_of(c, &args, 3, 3).expect("the list entry");
    assert_eq!(
        list_arm_shapes(c, &args, rule, 3, &|_| false),
        Ok(vec![(0, 3), (1, 3), (2, 3)])
    );
    let p = rig("pfxlqrouteall 1 2", "1 2 3", 3, "");
    let e = queue(&p).expect_err("refused").into_text();
    assert!(
        e.contains("creation arguments (2) give `pfxlqrouteall 1 2` the lets"),
        "{}",
        e
    );
    // bare: outlet 0 or the unmatched outlet 1
    let p = rig("pfxlqrouteall", "0 1 2", 2, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 3), (1, 3)]]);
    assert_eq!(
        prints(&q, vec![(1, vec![0.0, 1.0, 2.0])]),
        vec!["o1: 0 1 2"]
    );
}

/// The empty list (a bang) into `fold` sends one float, its `@0=0:1` arm; a float is a list of one.
#[test]
fn an_empty_list_of_an_at0_entry_has_its_arm() {
    let c = class("pfxlqfold");
    assert!(list_rule_of(c, &[], 3, 0).is_some());
    let p = rig("pfxlqfold", "bang", 1, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 1)]]);
    assert_eq!(prints(&q, vec![(0, vec![0.25])]), vec!["o0: 0.25"]);
    let p = rig("pfxlqfold", "2.5", 1, "");
    assert_eq!(arms_of(&queue(&p).expect("lowers")), vec![vec![(0, 1)]]);
    // an entry without the suffix keeps the outlet tokens for the empty list
    let c = class("pfxlqceil");
    assert!(list_rule_of(c, &[], 3, 0).is_none());
}

/// A list into `unmerge` whose group-size inlet 1 is connected (a counter feeds it) is refused with the run-time
/// text, naming the class; a float into it still builds (its one atom leaves outlet 0 whatever the size).
#[test]
fn a_connected_group_size_inlet_refuses_a_list() {
    let rest = "#X obj 0 0 loadbang;\n#X msg 0 0 2;\n#X connect 7 0 8 0;\n#X connect 8 0 2 1;\n";
    let p = rig("pfxlqunmerge 3", "1 2 3 4 5", 4, rest);
    let e = queue(&p).expect_err("refused").into_text();
    assert!(e.contains("`pfxlqunmerge` (node 2)"), "{}", e);
    assert!(e.contains(PD_EXT_LIST_RUNTIME_REFUSAL), "{}", e);
    // the float's call, then the size's write into inlet 1 (no arm)
    let p = rig("pfxlqunmerge 3", "7", 4, rest);
    assert_eq!(
        arms_of(&queue(&p).expect("lowers")),
        vec![vec![(0, 1)], Vec::new()]
    );
}

/// A rule's message of 65 floats out of a connected outlet is past the outlet hook's 64: refused naming the class;
/// one of 64 builds.
#[test]
fn an_arm_past_the_outlet_hook_is_refused() {
    let floats = |n: usize| (1..=n).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
    let p = rig("pfxlqceil", &floats(64), 1, "");
    assert_eq!(arms_of(&queue(&p).expect("lowers")), vec![vec![(0, 64)]]);
    let p = rig("pfxlqceil", &floats(65), 1, "");
    let e = queue(&p).expect_err("refused").into_text();
    assert!(e.contains("`pfxlqceil` (node 2)"), "{}", e);
    assert!(e.contains(PD_EXT_LIST_ARM_REFUSAL), "{}", e);
    assert!(PD_EXT_LIST_ARM_REFUSAL.contains(&format!(
        "more than {} floats",
        crate::control::ext::LIST_OUTLET_MAX
    )));
    // not connected: the runtime clips a message nothing reads
    let p = rig("pfxlqceil", &floats(65), 0, "");
    assert_eq!(arms_of(&queue(&p).expect("lowers")), vec![Vec::new()]);
}

/// The empty list (a bang) into `quantizer` sends the empty list, its `@0=0:0` arm of no float, which a `print` prints
/// as `bang` (`print_list` of no atom); a list of 3 has its arm of three floats.
#[test]
fn an_at0_entry_of_no_atom_sends_the_empty_list() {
    let c = class("pfxlqquantizer");
    assert!(list_rule_of(c, &[], 3, 0).is_some());
    let p = rig("pfxlqquantizer", "bang", 1, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 0)]]);
    assert_eq!(prints(&q, vec![(0, Vec::new())]), vec!["o0: bang"]);
    // the arm's message is the empty list as the queue holds it (a bare `list`), not a bang
    let QStmt::ExtCall { arms, .. } = q.targets[0]
        .body
        .iter()
        .find(|s| matches!(s, QStmt::ExtCall { .. }))
        .expect("the call")
    else {
        unreachable!()
    };
    let into_list = rig(
        "pfxlqquantizer",
        "bang",
        0,
        "#X obj 0 0 list append 7;\n#X obj 0 0 print o0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let q2 = queue(&into_list).expect("lowers");
    assert_eq!(prints(&q2, vec![(0, Vec::new())]), vec!["o0: 7"]);
    assert_eq!(arms[0].nfloats, 0);
    let p = rig("pfxlqquantizer", "1 2 3", 1, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 3)]]);
    assert_eq!(
        prints(&q, vec![(0, vec![1.0, 2.0, 3.0])]),
        vec!["o0: 1 2 3"]
    );
}

/// The reference machine posts the drop of a message no arm of its outlet takes once per instance, and nothing for a
/// message from an outlet with no arm (not connected), as the hook and the runtime do.
#[test]
fn the_reference_machine_posts_a_drop_once_per_instance() {
    // `delace 3` given 4 floats with only outlet 0 connected: its arm is (0, 2)
    let p = rig("pfxlqdelace 3", "1 2 3 4", 1, "");
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 2)]]);
    // outlet 2 has no arm: silent; outlet 0's message of 3 is dropped with the post, its second drop silent
    assert_eq!(
        prints(
            &q,
            vec![(2, vec![3.0]), (0, vec![1.0, 2.0, 3.0]), (0, vec![1.0])]
        ),
        vec!["pdlang_post: pdlang: pfxlqdelace outlet 0 emitted a message of an undeclared shape, dropped"]
    );
    assert_eq!(prints(&q, vec![(2, vec![3.0])]), Vec::<String>::new());
}

/// `op - a1 .. ak` (k 1..3) given L floats (1..6): one arm of max(L, k) floats on outlet 0, by the rule and in the
/// queue's call, and the reference machine runs it.
#[test]
fn op_given_l_floats_sends_the_wider_of_l_and_its_right_operand() {
    let c = class("pfxlqop");
    for k in 1..=3usize {
        let operand: Vec<String> = (1..=k).map(|i| (10 * i).to_string()).collect();
        let obj = format!("pfxlqop - {}", operand.join(" "));
        let mut args = vec![Arg::Sym("-".to_string())];
        args.extend(nums(&(1..=k).map(|i| 10.0 * i as f64).collect::<Vec<_>>()));
        for l in 1..=6usize {
            let rule = list_rule_of(c, &args, 3, l).expect("the list entry");
            assert_eq!(
                list_arm_shapes(c, &args, rule, l, &|_| false),
                Ok(vec![(0, l.max(k))]),
                "k {} L {}",
                k,
                l
            );
            let msg: Vec<String> = (1..=l).map(|i| format!("{}.5", i)).collect();
            let q = queue(&rig(&obj, &msg.join(" "), 1, "")).expect("lowers");
            assert_eq!(
                arms_of(&q),
                vec![vec![(0, l.max(k) as u32)]],
                "k {} L {}",
                k,
                l
            );
        }
    }
    let q = queue(&rig("pfxlqop - 10 20 30", "1 2", 1, "")).expect("lowers");
    assert_eq!(
        prints(&q, vec![(0, vec![-9.0, -18.0, -29.0])]),
        vec!["o0: -9 -18 -29"]
    );
}

/// A float into `op + 10 20` sends two atoms: the `float` entry's arm of two floats, and the box's heap holds the two
/// atoms' buffer the call grows (the `list` rule read at two atoms) past its constructor's 32 bytes; into `op + 10` it
/// sends one float, with no buffer (`outlet_float`).
#[test]
fn a_float_into_op_of_two_right_operand_atoms_sends_two() {
    let c = class("pfxlqop");
    let args = [Arg::Sym("+".to_string()), Arg::Num(10.0), Arg::Num(20.0)];
    let rule = list_rule_of(c, &args, 1, 1).expect("the float entry");
    assert_eq!(
        list_arm_shapes(c, &args, rule, 1, &|_| false),
        Ok(vec![(0, 2)])
    );
    let q = queue(&rig("pfxlqop + 10 20", "1.25", 1, "")).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 2)]]);
    assert_eq!(
        prints(&q, vec![(0, vec![11.25, 21.25])]),
        vec!["o0: 11.25 21.25"]
    );
    assert_eq!(
        box_heaps(&q.exts, Some(&q), 48000).expect("sized"),
        vec![64]
    );
    // a list of one into it takes the same buffer; a float into `op + 10` none
    let q = queue(&rig("pfxlqop + 10 20", "list 1.25", 1, "")).expect("lowers");
    assert_eq!(
        box_heaps(&q.exts, Some(&q), 48000).expect("sized"),
        vec![64]
    );
    let q = queue(&rig("pfxlqop + 10", "1.25", 1, "")).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 1)]]);
    assert_eq!(
        box_heaps(&q.exts, Some(&q), 48000).expect("sized"),
        vec![32]
    );
    // a run-time float into `op + 10 20 30` takes three atoms' buffer; the empty list before it (the outlet token's
    // arm, which `op` never sends from for it) takes none
    let rest =
        "#X obj 0 0 loadbang;\n#X obj 0 0 random 9;\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n";
    let q = queue(&rig("pfxlqop + 10 20 30", "list", 1, rest)).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 1)], vec![(0, 3)]]);
    assert_eq!(
        box_heaps(&q.exts, Some(&q), 48000).expect("sized"),
        vec![80]
    );
}

/// A message into `op`'s right inlet (its proxy, inlet 1) sets the right operand, so the lengths it sends are known
/// only at run time: a list of two or more floats into that inlet, and a call into inlet 0 of a box of two or more
/// right-operand floats while the inlet is connected (a float there makes it one), are refused with the run-time text,
/// naming the class. A box of one right-operand float given floats there keeps its lengths, and builds.
#[test]
fn a_connected_right_operand_inlet_of_op_is_refused() {
    let into_1 = |m: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n",
            m
        )
    };
    // the empty list into inlet 0 is no call of the rule: the list into the proxy is the one refused
    for (obj, msg, right) in [
        ("pfxlqop + 10", "1 2 3", "10 20"),
        ("pfxlqop + 10", "list", "10 20"),
        ("pfxlqop + 10 20", "1 2 3", "10"),
        ("pfxlqop + 10 20", "1.5", "10"),
    ] {
        let p = rig(obj, msg, 1, &into_1(right));
        let e = queue(&p).expect_err("refused").into_text();
        assert!(e.contains("`pfxlqop` (node 2)"), "{}", e);
        assert!(e.contains(PD_EXT_LIST_RUNTIME_REFUSAL), "{}", e);
    }
    // the list's call, then the proxy's (the outlet token's arm, a proxy's call keeping the tokens)
    let p = rig("pfxlqop + 10", "1 2 3", 1, &into_1("10"));
    assert_eq!(
        arms_of(&queue(&p).expect("lowers")),
        vec![vec![(0, 3)], vec![(0, 1)]]
    );
    let c = class("pfxlqop");
    let wide = [Arg::Sym("+".to_string()), Arg::Num(10.0), Arg::Num(20.0)];
    let rule = list_rule_of(c, &wide, 3, 3).expect("the list entry");
    assert_eq!(
        list_arm_shapes(c, &wide, rule, 3, &|i| i.index() == 1),
        Err(PD_EXT_LIST_RUNTIME_REFUSAL)
    );
    let one = [Arg::Sym("+".to_string()), Arg::Num(10.0)];
    assert_eq!(
        list_arm_shapes(c, &one, rule, 3, &|i| i.index() == 1),
        Ok(vec![(0, 3)])
    );
}

/// `slice 2` given 5 floats: the atoms past the count out of outlet 1, then the first two out of outlet 0, and the
/// reference machine runs both arms; `slice -2` cuts the last two off for outlet 1; a float leaves outlet 0 at a count of
/// 0 or more and outlet 1 below; a list no longer than the count leaves outlet 0 whole.
#[test]
fn slice_2_cuts_a_list_at_its_count() {
    let q = queue(&rig("pfxlqslice 2", "1 2 3 4 5", 2, "")).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(1, 3), (0, 2)]]);
    assert_eq!(
        prints(&q, vec![(1, vec![3.0, 4.0, 5.0]), (0, vec![1.0, 2.0])]),
        vec!["o1: 3 4 5", "o0: 1 2"]
    );
    for (obj, msg, arms) in [
        ("pfxlqslice -2", "1 2 3 4 5", vec![(1, 2), (0, 3)]),
        ("pfxlqslice 2", "7", vec![(0, 1)]),
        ("pfxlqslice -2", "7", vec![(1, 1)]),
        ("pfxlqslice", "1 2 3", vec![(0, 3)]),
        ("pfxlqslice 2", "1 2", vec![(0, 2)]),
        ("pfxlqslice -3", "1 2", vec![(1, 2)]),
    ] {
        let q = queue(&rig(obj, msg, 2, "")).expect("lowers");
        assert_eq!(arms_of(&q), vec![arms], "{} given {}", obj, msg);
    }
    // only the connected outlet has its arm
    let q = queue(&rig("pfxlqslice 2", "1 2 3 4 5", 1, "")).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 2)]]);
}

/// A list of two or more floats into `slice` whose count inlet 1 is connected is refused with the run-time text, naming
/// the class; a float into it builds, an arm on each of outlets 0 and 1 (the count's sign picks one at run time).
#[test]
fn a_connected_count_inlet_of_slice_refuses_a_list() {
    let rest = "#X obj 0 0 loadbang;\n#X msg 0 0 -1;\n#X connect 5 0 6 0;\n#X connect 6 0 2 1;\n";
    let p = rig("pfxlqslice 2", "1 2 3", 2, rest);
    let e = queue(&p).expect_err("refused").into_text();
    assert!(e.contains("`pfxlqslice` (node 2)"), "{}", e);
    assert!(e.contains(PD_EXT_LIST_RUNTIME_REFUSAL), "{}", e);
    // the float's call, then the count's write into inlet 1 (no arm)
    let q = queue(&rig("pfxlqslice 2", "7", 2, rest)).expect("lowers");
    assert_eq!(arms_of(&q), vec![vec![(0, 1), (1, 1)], Vec::new()]);
    assert_eq!(prints(&q, vec![(1, vec![7.0])]), vec!["o1: 7"]);
    let c = class("pfxlqslice");
    let args = nums(&[2.0]);
    let rule = list_rule_of(c, &args, 3, 3).expect("the list entry");
    assert_eq!(
        list_arm_shapes(c, &args, rule, 3, &|i| i.index() == 1),
        Err(PD_EXT_LIST_RUNTIME_REFUSAL)
    );
    assert_eq!(
        list_arm_shapes(c, &args, rule, 1, &|i| i.index() == 1),
        Ok(vec![(0, 1), (1, 1)])
    );
    assert_eq!(
        list_arm_shapes(c, &args, rule, 3, &|_| false),
        Ok(vec![(1, 1), (0, 2)])
    );
}
