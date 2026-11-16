//! Cycle 101 (w2-tabw, B-OP7): the signal-rate table objects keep their refusal, with a true text
//! (`SIGNAL_TABLE_REFUSAL`, quotes `35ea9b65:harness/evidence/tabw-cycle101/hvcc_quotes101b.txt`), and the control
//! table objects keep theirs unchanged (B26).
use super::hvcc_test::parse_patch_file;
use super::*;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", text).expect("parses")
}

/// A `loadbang` bang into a `tabwrite~` (probe t101_start0's control part). Cycle 165 (w1-hvtabwrite, D7 step 3): hvcc
/// mode lowers it on the run-time queue (libs/pd/tabwrite~.pd's control part, `QSim::send_hv_tabw`): one writer's
/// cells, no signal-table text.
#[test]
fn tabwrite_sig_from_loadbang_has_true_text() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 10 phasor~ 1000;\n\
              #X obj 10 10 tabwrite~ t;\n#X obj 10 10 table t 2000;\n\
              #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n";
    let plan = ControlPlan::build(&pp(pd))
        .expect("lowers")
        .expect("a plan");
    let q = plan.queue.expect("the run-time queue");
    assert_eq!(q.tabw_cells.len(), 1);
    assert_eq!(q.tabw_cells[0].0, 2);
}

/// The three library patches' shape (a host `r` -> `sel` bang and a `stop` message into `tabwrite~`
/// inlet 0, beside its signal input). Cycle 165: lowered on the queue too; a `set` into it keeps a refusal with
/// its own text (HV_TABW_SET_REFUSAL), naming the `tabwrite~`.
#[test]
fn tabwrite_sig_from_host_receive_still_refused() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 table s 144000;\n#X obj 10 10 adc~;\n\
              #X obj 10 10 tabwrite~ s;\n#X obj 10 10 r Channel-Push;\n#X obj 10 10 sel 1 0;\n\
              #X msg 10 10 stop;\n#X obj 10 10 dac~;\n\
              #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 2 0;\n#X connect 4 1 5 0;\n\
              #X connect 5 0 2 0;\n#X connect 1 0 6 0;\n";
    let plan = ControlPlan::build(&pp(pd))
        .expect("lowers")
        .expect("a plan");
    assert_eq!(plan.queue.expect("the queue").tabw_cells.len(), 1);
    let set = pd.replace("#X msg 10 10 stop;", "#X msg 10 10 set t;");
    let e = ControlPlan::build(&pp(&set)).unwrap_err();
    assert!(e.contains("`tabwrite~` (node 2)"), "{e}");
    assert!(e.contains(HV_TABW_SET_REFUSAL), "{e}");
}

/// The control table objects keep the shared text (B26).
#[test]
fn control_tables_keep_their_text() {
    let none = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 10 1;\n\
                #X obj 10 10 tabread t;\n#X obj 10 10 print p;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    assert_eq!(
        ControlPlan::build(&pp(none)).unwrap_err(),
        "control: `tabread` (node 2): tables are outside the static loadbang schedule"
    );
}
