#!/usr/bin/env python3
"""Narrow the pdlang-control crate's `pub` surface to what other crates name.

Run once from the repository root on the unnarrowed tree: every `pub` item,
field, method and `pub use` in crates/pdlang-control/src becomes `pub(crate)`,
except the declarations in KEEP and lib.rs's two `pub mod` lines. KEEP holds
what the all-targets workspace build and clippy (-D warnings) need: an item
another crate names (test code included), the type of a kept `pub` field or
signature (private_interfaces), the declaration behind a kept `pub use`, and a
`pub use` member that would be an unused import once narrowed. Only the
visibility qualifier changes; no line is added, removed or moved.

KEEP keys are `path:line` (path relative to crates/pdlang-control/src, line of
the unnarrowed file) for a declaration, and `path:line:name` for one member of
a `pub use` statement (the line the member is written on).
"""
import pathlib
import re
import sys

SRC = pathlib.Path("crates/pdlang-control/src")
DECL = re.compile(r"^(\s*)pub (fn|struct|enum|const|static|type|trait|mod|unsafe|use|[a-z_0-9]+:)")
LIB_KEEP = {"lib.rs:14", "lib.rs:16"}

KEEP = set(
    """
control.rs:64:BinOp
control.rs:64:PD_EXP_MAX_BITS
control.rs:64:PD_MAXLOG_BITS
control.rs:64:UnOp
control.rs:64:pd_acoustic_k
control.rs:64:unop_k_log10
control.rs:64:unop_k_log2
control.rs:67:pd_array_quantile
control.rs:68:TableDef
control.rs:87:hv_hash_str
control.rs:87:pd_mtab_init
control.rs:87:pd_sigset_box
control.rs:87:pd_tab_set_names
control.rs:87:table_defs
control.rs:87:uses_control_tables
control.rs:88:MAX_TABLE_LEN
control.rs:90:pd_array_extreme
control.rs:90:pd_array_range
control.rs:90:pd_array_sum
control.rs:100:binop_arg_warnings
control.rs:100:check_cyclone_bitwise_lets
control.rs:100:check_pow_lets
control.rs:100:desugar_gui
control.rs:101:drop_cyclone_bitwise_messages
control.rs:101:drop_plain_inlet_messages
control.rs:101:else_knob_as_knob
control.rs:102:expand_clip_controls
control.rs:102:expand_lop_controls
control.rs:102:insert_binop_vars
control.rs:102:insert_cyclone_cmp_vars
control.rs:124:HV_TABREAD_REFUSAL
control.rs:124:c_float_literal
control.rs:127:PD_LS_SEND_SYNC
control.rs:132:check_lowered_classes
control.rs:133:B50_NOT_LOWERED
control.rs:136:HVCC_REJECTS
control.rs:136:check_lowered_classes_env
control.rs:136:check_sig_subpatch
control.rs:136:is_signal_only_outlet_class
control.rs:137:SIGSUB_DELAY_CLASSES
control.rs:137:SIGSUB_SENDRECV_CLASSES
control.rs:149:ms2samples
control.rs:149:pd_effect
control.rs:149:pd_print_ts
control.rs:149:pd_tpt
control.rs:150:PD_PRINT_EPS
control.rs:150:PD_UNITS_PER_MS
control.rs:150:pd_time
control.rs:153:TEvent
control.rs:154:TVal
control.rs:155:ThrPlan
control.rs:161:timer_value
control.rs:161:ts_eval
control.rs:162:SIGCTL_THR_OUT_REFUSAL
control.rs:162:SigCtl
control.rs:162:TAct
control.rs:162:TAtom
control.rs:162:TS_ONE_SAMPLE
control.rs:162:TTree
control.rs:162:TimedPlan
control.rs:179:HOST_MAX_FLOATS
control.rs:179:HOST_NODES
control.rs:179:has_midi_out_send
control.rs:179:is_midi_obj
control.rs:179:recv_label
control.rs:192:HOST_SEND_LABEL
control.rs:192:HostEvent
control.rs:199:pd_biquad_stable
control.rs:200:pd_env_args
control.rs:209:env_args
control.rs:209:has_host_param
control.rs:209:pd_biquad_list
control.rs:209:queue_census
control.rs:209:vcf_q_values
control.rs:216:ExternKind
control.rs:216:HostParam
control.rs:216:host_params
control.rs:216:param_info_lines
control.rs:220:cell_range_value
control.rs:221:pd_tabread4
control.rs:225:CellOp
control.rs:225:QAtom
control.rs:225:QCond
control.rs:225:QEnv
control.rs:225:pd_ms
control.rs:225:samples_of
control.rs:225:sclock_ms_unit
control.rs:225:sclock_rule
control.rs:225:sclock_units
control.rs:226:PD_UNITS_PER_SEC
control.rs:226:QE
control.rs:226:QStmt
control.rs:226:QV
control.rs:226:QueuePlan
control.rs:226:SClock
control.rs:226:THR_ACTIVE
control.rs:226:THR_FIRED
control.rs:226:THR_HI
control.rs:226:THR_HIDEAD
control.rs:227:THR_LO
control.rs:227:THR_LODEAD
control.rs:227:THR_STATE
control.rs:227:THR_WAIT
control.rs:229:sclock_print_eps
control.rs:229:sclock_sample
control.rs:229:sclock_tick
control.rs:229:sclock_timer_ms
control.rs:229:sclock_us
control.rs:230:QDelay
control.rs:230:QProc
control.rs:230:QSnap
control.rs:230:QTabDone
control.rs:230:QTarget
control.rs:230:QThr
control.rs:255:delay_slot_base
control.rs:261:q_tabsel_target
control.rs:263:build_queue
control.rs:263:pd_ctl_edge
control.rs:263:q_hv_tabw_target
control.rs:263:q_tabosc_target
control.rs:263:q_tabplay_target
control.rs:263:q_tabw_target
control.rs:264:HV_TABW_CMD
control.rs:264:HV_TABW_SET_REFUSAL
control.rs:264:HV_TABW_START_REFUSAL
control.rs:264:HV_TABW_VAL
control.rs:264:tabw_ctl_src
control.rs:265:PD_TABO_MSG_REFUSAL
control.rs:265:PD_TABPLAY_MSG_REFUSAL
control.rs:265:PD_TABPLAY_SET_REFUSAL
control.rs:273:lower_hv_init
control.rs:287:pd_line_is_ramp
control.rs:288:PdLine
control.rs:288:pd_bigorsmall
control.rs:288:pd_line_nticks
control.rs:291:pd_array_random_init_state
control.rs:292:pd_array_random_step
control.rs:319:PD_LINE_DONE_SINCE
control.rs:319:PL_IN1
control.rs:319:PL_INV
control.rs:319:PL_PREV
control.rs:319:PL_SET
control.rs:319:PL_TARGET
control.rs:319:PL_TTIME
control.rs:350
control.rs:374
control.rs:399
control.rs:402
control.rs:405
control.rs:409
control.rs:411
control.rs:416
control.rs:426
control.rs:428
control.rs:430
control.rs:432
control.rs:434
control.rs:439
control.rs:443
control.rs:447
control.rs:451
control.rs:455
control.rs:460
control.rs:463
control.rs:469
control.rs:475
control.rs:477
control.rs:479
control.rs:485
control.rs:539
control/build_queue.rs:444
control/build_queue.rs:2109
control/build_queue.rs:2120
control/build_queue.rs:2134
control/build_queue.rs:2147
control/build_queue.rs:2148
control/build_queue.rs:2170
control/build_queue.rs:2176
control/build_queue.rs:2234
control/build_queue.rs:2260
control/build_queue.rs:2273
control/build_queue.rs:2290
control/build_queue.rs:2329
control/build_queue.rs:2335
control/build_queue.rs:2340
control/classes.rs:11
control/classes.rs:60
control/classes.rs:65
control/classes.rs:79
control/classes.rs:241
control/classes.rs:308
control/classes.rs:638
control/classes.rs:649
control/desugar.rs:51
control/desugar.rs:107
control/desugar.rs:157
control/desugar.rs:189
control/desugar.rs:344
control/desugar.rs:625
control/desugar.rs:745
control/desugar.rs:905
control/desugar.rs:1004
control/desugar.rs:1143
control/desugar.rs:1192
control/host.rs:56
control/host.rs:83
control/host.rs:86
control/host.rs:276
control/host.rs:331
control/host.rs:340
control/host.rs:345
control/hvinit.rs:276
control/msg.rs:41
control/msg.rs:102
control/ops.rs:16
control/ops.rs:166
control/ops.rs:167
control/ops.rs:601
control/ops.rs:677
control/ops.rs:678
control/ops.rs:679
control/ops.rs:680
control/ops.rs:681
control/ops.rs:682
control/ops.rs:683
control/ops.rs:684
control/ops.rs:685
control/ops.rs:686
control/ops.rs:784
control/ops.rs:787
control/params.rs:31
control/params.rs:60
control/params.rs:61
control/params.rs:62
control/params.rs:63
control/params.rs:64
control/params.rs:65
control/params.rs:66
control/params.rs:67
control/params.rs:68
control/params.rs:412
control/params.rs:645
control/params.rs:667
control/params.rs:891
control/params.rs:909
control/params.rs:924
control/params.rs:1193
control/params.rs:1369
control/params.rs:1416
control/pdctlline.rs:32
control/pdctlline.rs:34
control/pdctlline.rs:37
control/pdctlline.rs:39
control/pdctlline.rs:41
control/pdctlline.rs:43
control/pdctlline.rs:50
control/pdline.rs:18
control/pdline.rs:29
control/pdline.rs:34
control/pdline.rs:41
control/pdline.rs:42
control/pdline.rs:43
control/pdline.rs:44
control/pdline.rs:45
control/pdline.rs:46
control/pdline.rs:47
control/pdline.rs:48
control/pdline.rs:53
control/pdline.rs:89
control/pdline.rs:110
control/pdline.rs:117
control/pdline.rs:126
control/pdrandom.rs:66
control/pdrandom.rs:78
control/pipebound.rs:50
control/plan.rs:55
control/plan.rs:1633
control/plan.rs:1638
control/plan.rs:1709
control/plan.rs:1716
control/plan.rs:1720
control/plan.rs:1727
control/plan.rs:1734
control/plan.rs:1742
control/plan.rs:1752
control/prims.rs:159
control/prims.rs:168
control/prims.rs:169
control/prims.rs:170
control/prims.rs:171
control/prims.rs:173
control/prims.rs:182
control/prims.rs:220
control/prims.rs:658
control/prims.rs:914
control/prims.rs:935
control/prims.rs:961
control/prims.rs:987
control/prims.rs:1615
control/prims.rs:1654
control/prims.rs:1778
control/queue.rs:18
control/queue.rs:25
control/queue.rs:33
control/queue.rs:115
control/queue.rs:133
control/queue.rs:146
control/queue.rs:159
control/queue.rs:261
control/queue.rs:262
control/queue.rs:264
control/queue.rs:278
control/queue.rs:279
control/queue.rs:282
control/queue.rs:284
control/queue.rs:286
control/queue.rs:293
control/queue.rs:302
control/queue.rs:303
control/queue.rs:304
control/queue.rs:305
control/queue.rs:306
control/queue.rs:312
control/queue.rs:313
control/queue.rs:314
control/queue.rs:315
control/queue.rs:323
control/queue.rs:324
control/queue.rs:325
control/queue.rs:326
control/queue.rs:335
control/queue.rs:336
control/queue.rs:337
control/queue.rs:338
control/queue.rs:343
control/queue.rs:344
control/queue.rs:345
control/queue.rs:346
control/queue.rs:347
control/queue.rs:348
control/queue.rs:349
control/queue.rs:352
control/queue.rs:357
control/queue.rs:361
control/queue.rs:367
control/queue.rs:376
control/queue.rs:378
control/queue.rs:379
control/queue.rs:381
control/queue.rs:383
control/queue.rs:385
control/queue.rs:388
control/queue.rs:391
control/queue.rs:396
control/queue.rs:402
control/queue.rs:407
control/queue.rs:411
control/queue.rs:414
control/queue.rs:417
control/queue.rs:421
control/queue.rs:425
control/queue.rs:428
control/queue.rs:431
control/queue.rs:434
control/queue.rs:438
control/queue.rs:442
control/queue.rs:446
control/queue.rs:451
control/queue.rs:457
control/queue.rs:463
control/queue.rs:471
control/queue.rs:475
control/queue.rs:481
control/queue.rs:486
control/queue.rs:489
control/queue.rs:500
control/queue.rs:504
control/queue.rs:509
control/queue.rs:521
control/queue.rs:523
control/queue.rs:529
control/queue.rs:534
control/queue.rs:537
control/queue.rs:544
control/queue.rs:555
control/queue.rs:562
control/queue.rs:584
control/queue.rs:599
control/queue.rs:609
control/queue.rs:614
control/queue.rs:620
control/queue.rs:823
control/queue.rs:830
control/queue.rs:841
control/queue.rs:854
control/queue.rs:876
control/queue.rs:882
control/queue.rs:896
control/queue.rs:938
control/queue.rs:954
control/queue.rs:1028
control/queue.rs:1738
control/sim.rs:113
control/timed.rs:283
control/timed.rs:396
control/timed.rs:438
control/timed.rs:449
control/timed.rs:470
control/timed.rs:471
control/timed.rs:472
control/timed.rs:473
control/timed.rs:474
control/timed.rs:475
control/timed.rs:476
control/timed.rs:480
control/timed.rs:485
control/timed.rs:489
control/timed.rs:490
control/timed.rs:493
control/timed.rs:499
control/timed.rs:500
control/timed.rs:503
control/timed.rs:504
control/timed.rs:505
control/timed.rs:510
control/timed.rs:522
control/timed.rs:523
control/timed.rs:524
control/timed.rs:530
control/timed.rs:531
control/timed.rs:534
control/timed.rs:543
control/timed.rs:550
control/timed.rs:559
control/timed.rs:571
control/timed.rs:600
control/timed.rs:638
control/timed.rs:643
cyclone_classes.rs:16
cyclone_classes.rs:32
cyclone_classes.rs:35
cyclone_classes.rs:41
cyclone_classes.rs:46
cyclone_classes.rs:53
cyclone_classes.rs:58
cyclone_classes.rs:69
""".split()
)


def use_members(lines, start):
    """The members of the `pub use` starting at `start`: (line index, name), and the end index."""
    out = []
    i = start
    while True:
        text = lines[i]
        body = text.split("use ", 1)[1] if i == start else text
        for name in re.findall(r"([A-Za-z_][A-Za-z0-9_]*)\s*(?=[,};]|$)", body.split("//")[0]):
            out.append((i, name))
        if ";" in text:
            return out, i
        i += 1


def main():
    used = set()
    mixed = []
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(SRC).as_posix()
        if rel.endswith("_tests.rs"):
            continue
        lines = path.read_text().split("\n")
        for i, text in enumerate(lines):
            m = DECL.match(text)
            if not m:
                continue
            key = f"{rel}:{i + 1}"
            if key in LIB_KEEP:
                continue
            if m.group(2) == "use":
                members, _ = use_members(lines, i)
                keys = [f"{rel}:{j + 1}:{n}" for j, n in members]
                kept = [k for k in keys if k in KEEP]
                used.update(kept)
                if kept and len(kept) != len(keys):
                    mixed.append((key, kept, [k for k in keys if k not in KEEP]))
                    continue
                if kept:
                    continue
            elif key in KEEP:
                used.add(key)
                continue
            lines[i] = text.replace("pub ", "pub(crate) ", 1)
        path.write_text("\n".join(lines))
    for key, kept, rest in mixed:
        print(f"MIXED {key} kept={kept} narrowable={rest}")
    for key in sorted(KEEP - used):
        print(f"UNUSED KEEP {key}")
    return 1 if mixed or KEEP - used else 0


if __name__ == "__main__":
    sys.exit(main())
