//! A host target's optional arms ([`super::HostSave`]): an arm that fails is undone without a copy of the whole
//! sim, and the plan is the one the whole copy gives, in hvcc mode and in the pd modes.

use super::HOST_ARM_WHOLE_TEST;
use crate::control::*;
use crate::pdparse::{parse_patch, CompatMode};
use std::sync::atomic::Ordering;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// Host receivers whose optional arms build and fail: `a` into `[print a]` (it takes every message), `b` into
/// `[f 7]` (no run-time symbol), `c` into `[route foo]` (a selector), `d` into a `[t a a]` that prints the message
/// and then sends it into `[+ 1]` (a symbol fails there after the print is generated), and an `@hv_event` `e`.
const ARMS: &str = "#N canvas 0 0 100 100 10;\n\
     #X obj 0 0 r a @hv_param;\n#X obj 0 0 print a;\n\
     #X obj 0 0 r b @hv_param;\n#X obj 0 0 f 7;\n#X obj 0 0 print b;\n\
     #X obj 0 0 r c @hv_param;\n#X obj 0 0 route foo;\n#X obj 0 0 print c;\n\
     #X obj 0 0 r d @hv_param;\n#X msg 0 0 \\$1;\n#X obj 0 0 print d;\n#X obj 0 0 + 1;\n#X obj 0 0 print d2;\n\
     #X obj 0 0 r e @hv_event;\n#X obj 0 0 print e;\n\
     #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
     #X connect 6 1 7 0;\n#X connect 8 0 9 0;\n#X connect 8 0 10 0;\n#X connect 9 0 11 0;\n#X connect 11 0 12 0;\n\
     #X connect 13 0 14 0;\n";

/// The plan of [`ARMS`] in mode `m`, each failed arm undone from a copy of the whole sim (`whole`) or not, with the
/// added bang arm of receiver `fail` (if any) failing after it is generated (`HOST_BANG_FAIL_TEST`).
fn plan(m: CompatMode, whole: bool, fail: Option<&str>) -> QueuePlan {
    let mut p = parse_patch(ARMS).expect("parses");
    p.compat = m;
    super::HOST_BANG_FAIL_TEST.with(|c| *c.borrow_mut() = fail.map(str::to_string));
    HOST_ARM_WHOLE_TEST.store(whole, Ordering::SeqCst);
    let r = ControlPlan::build(&desugar_gui(&p));
    HOST_ARM_WHOLE_TEST.store(false, Ordering::SeqCst);
    super::HOST_BANG_FAIL_TEST.with(|c| *c.borrow_mut() = None);
    r.expect("lowers")
        .expect("has control")
        .queue
        .expect("a queue plan")
}

/// The headers of the host target of `name`.
fn hdrs(q: &QueuePlan, name: &str) -> Vec<u32> {
    q.targets
        .iter()
        .find(|t| t.host == Some(hv_hash_str(name)))
        .expect("a host target")
        .host_hdrs
        .clone()
}

/// The plan is the whole copy's, in every mode, with arms that fail on their own (pd modes: `d`'s `symbol S`, a
/// symbol into `[+ 1]`) and with a bang arm that fails after it is generated: `a`'s, before its other optional arms
/// (hvcc mode's typed element lists, the pd modes' `symbol S` and lists), and `b`'s. The one test that sets
/// [`HOST_ARM_WHOLE_TEST`].
#[test]
fn failed_host_arms_leave_the_plan_of_a_whole_copy() {
    for m in MODES {
        for fail in [None, Some("a"), Some("b")] {
            let q = plan(m, false, fail);
            assert!(
                q == plan(m, true, fail),
                "{m:?} fail={fail:?}: the plans differ"
            );
            for n in ["a", "b"] {
                assert_eq!(
                    hdrs(&q, n).contains(&0),
                    fail != Some(n),
                    "{m:?} fail={fail:?}: {n}'s bang"
                );
            }
        }
        let q = plan(m, false, None);
        let (a, d) = (hdrs(&q, "a"), hdrs(&q, "d"));
        // `a` takes its optional arms (5: the float counts and the bang)
        assert!(a.len() > 5, "{m:?}: {a:?}");
        if m != CompatMode::Hvcc {
            assert!(
                d.len() > 5 && a.iter().any(|h| !d.contains(h)),
                "{m:?}: {d:?} vs {a:?}"
            );
        }
    }
}
