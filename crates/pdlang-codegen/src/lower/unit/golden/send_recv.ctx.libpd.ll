; ModuleID = 't'
source_filename = "t"


; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_init_blocks(ptr %blocks, double %sr) {
entry:
  %block0_p = getelementptr inbounds ptr, ptr %blocks, i32 0
  %ctx = load ptr, ptr %block0_p, align 4
  %pd_inv_sr = fdiv double 1.000000e+00, %sr
  %pd_conv = fptrunc double %pd_inv_sr to float
  %pd_conv32 = fmul float %pd_conv, f0x4F800000
  %pd_conv43 = fmul float %pd_conv32, 2.048000e+03
  %pdosc_fx = fmul float 4.400000e+02, %pd_conv43
  %rint_abs = call float @llvm.fabs.f32(float %pdosc_fx)
  %rint_small = fcmp olt float %rint_abs, f0x4B000000
  %rint_c = call float @llvm.copysign.f32(float f0x4B000000, float %pdosc_fx)
  %rint_s = fadd float %pdosc_fx, %rint_c
  %rint_d = fsub float %rint_s, %rint_c
  %rint_r = select i1 %rint_small, float %rint_d, float %pdosc_fx
  %pdosc_w = fptosi float %rint_r to i64
  %pdosc_wh = ashr i64 %pdosc_w, 11
  %pdosc_inc = trunc i64 %pdosc_wh to i32
  %pdosc_wl = trunc i64 %pdosc_w to i32
  %pdosc_steplo = and i32 %pdosc_wl, 2047
  %phase_l = getelementptr inbounds i8, ptr %ctx, i32 0
  store i32 0, ptr %phase_l, align 4
  %pdosc_lo0 = getelementptr inbounds i32, ptr %phase_l, i32 1
  store i32 0, ptr %pdosc_lo0, align 4
  %pdosc_steplo0 = getelementptr inbounds i32, ptr %phase_l, i32 2
  store i32 %pdosc_steplo, ptr %pdosc_steplo0, align 4
  %pdosc_cnt0 = getelementptr inbounds i32, ptr %phase_l, i32 3
  store i32 0, ptr %pdosc_cnt0, align 4
  %srblk0_buf = getelementptr inbounds i8, ptr %ctx, i32 16
  call void @llvm.memset.p0.i32(ptr align 4 %srblk0_buf, i8 0, i32 256, i1 false)
  %srblk_tick = getelementptr inbounds i8, ptr %ctx, i32 272
  store i32 0, ptr %srblk_tick, align 4
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 276
  store i32 %pdosc_inc, ptr %osc0_inc, align 4
  ret void
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.copysign.f32(float, float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

define void @pdlang_process(ptr noalias %ctx, ptr %out, i32 %n) {
entry:
  %out.l.p = getelementptr inbounds ptr, ptr %out, i64 0
  %out.l = load ptr, ptr %out.l.p, align 4
  %out.r.p = getelementptr inbounds ptr, ptr %out, i64 1
  %out.r = load ptr, ptr %out.r.p, align 4
  %phase_l = getelementptr inbounds i8, ptr %ctx, i32 0
  %srblk0_buf = getelementptr inbounds i8, ptr %ctx, i32 16
  %srblk_tick = getelementptr inbounds i8, ptr %ctx, i32 272
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 276
  %osc0_inc.v = load i32, ptr %osc0_inc, align 4, !alias.scope !0, !noalias !3
  %bs64 = zext i32 %n to i64
  %i = alloca i32, align 4
  store i32 0, ptr %i, align 4
  %bs32 = trunc i64 %bs64 to i32
  br label %i.check

i.check:                                          ; preds = %i.inc, %entry
  %i.cur = load i32, ptr %i, align 4
  %i.lt = icmp ult i32 %i.cur, %bs32
  br i1 %i.lt, label %i.body, label %i.end

i.body:                                           ; preds = %i.check
  %i.w = zext i32 %i.cur to i64
  %srblk_tick.v = load i32, ptr %srblk_tick, align 4, !alias.scope !0, !noalias !3
  %srblk0_p = getelementptr inbounds float, ptr %srblk0_buf, i32 %srblk_tick.v
  %srblk0_rd = load float, ptr %srblk0_p, align 4, !alias.scope !0, !noalias !3
  %dac_l = fadd float %srblk0_rd, 0.000000e+00
  %idx_l = add i64 0, %i.w
  %gep = getelementptr float, ptr %out.l, i64 %idx_l
  store float %dac_l, ptr %gep, align 4, !alias.scope !3, !noalias !0
  %dac_r = fadd float %srblk0_rd, 0.000000e+00
  %gep1 = getelementptr float, ptr %out.r, i64 %idx_l
  store float %dac_r, ptr %gep1, align 4, !alias.scope !3, !noalias !0
  %pdosc_slp = getelementptr inbounds i32, ptr %phase_l, i32 2
  %pdosc_steplo.v = load i32, ptr %pdosc_slp, align 4, !alias.scope !0, !noalias !3
  %pdosc_lop = getelementptr inbounds i32, ptr %phase_l, i32 1
  %pdosc_phase = load i32, ptr %phase_l, align 4, !alias.scope !0, !noalias !3
  %pdosc_plo = load i32, ptr %pdosc_lop, align 4, !alias.scope !0, !noalias !3
  %pdosc_idx = lshr i32 %pdosc_phase, 21
  %pdosc_m = and i32 %pdosc_phase, 2097151
  %pdosc_ms = shl i32 %pdosc_m, 11
  %pdosc_fr = or i32 %pdosc_ms, %pdosc_plo
  %pdosc_frf = uitofp i32 %pdosc_fr to float
  %pdosc_frac = fmul float %pdosc_frf, f0x2F800000
  %pdtab_f1p = getelementptr inbounds [2049 x float], ptr @pdlang.pd_costab, i32 0, i32 %pdosc_idx
  %pdtab_f1 = load float, ptr %pdtab_f1p, align 4
  %pdtab_i1 = add i32 %pdosc_idx, 1
  %pdtab_f2p = getelementptr inbounds [2049 x float], ptr @pdlang.pd_costab, i32 0, i32 %pdtab_i1
  %pdtab_f2 = load float, ptr %pdtab_f2p, align 4
  %pdtab_d = fsub float %pdtab_f2, %pdtab_f1
  %pdtab_m = fmul float %pdosc_frac, %pdtab_d
  %pdtab_out = fadd float %pdtab_f1, %pdtab_m
  %pdosc_ls = add i32 %pdosc_plo, %pdosc_steplo.v
  %pdosc_carry = lshr i32 %pdosc_ls, 11
  %pdosc_lo2 = and i32 %pdosc_ls, 2047
  %pdosc_h1 = add i32 %pdosc_phase, %osc0_inc.v
  %pdosc_next = add i32 %pdosc_h1, %pdosc_carry
  %pdosc_cntp = getelementptr inbounds i32, ptr %phase_l, i32 3
  %pdosc_cnt = load i32, ptr %pdosc_cntp, align 4, !alias.scope !0, !noalias !3
  %pdosc_cnt1 = add i32 %pdosc_cnt, 1
  %pdosc_wrap = icmp eq i32 %pdosc_cnt1, 64
  %pdosc_gt = icmp ugt i32 %pdosc_lo2, 1024
  %pdosc_eq = icmp eq i32 %pdosc_lo2, 1024
  %pdosc_odd = trunc i32 %pdosc_next to i1
  %pdosc_tieup = and i1 %pdosc_eq, %pdosc_odd
  %pdosc_up = or i1 %pdosc_gt, %pdosc_tieup
  %pdosc_upi = zext i1 %pdosc_up to i32
  %pdosc_rnd = add i32 %pdosc_next, %pdosc_upi
  %pdosc_hi_out = select i1 %pdosc_wrap, i32 %pdosc_rnd, i32 %pdosc_next
  %pdosc_lo_out = select i1 %pdosc_wrap, i32 0, i32 %pdosc_lo2
  %pdosc_cnt_out = select i1 %pdosc_wrap, i32 0, i32 %pdosc_cnt1
  store i32 %pdosc_hi_out, ptr %phase_l, align 4, !alias.scope !0, !noalias !3
  store i32 %pdosc_lo_out, ptr %pdosc_lop, align 4, !alias.scope !0, !noalias !3
  store i32 %pdosc_cnt_out, ptr %pdosc_cntp, align 4, !alias.scope !0, !noalias !3
  %srblk0_bits = bitcast float %pdtab_out to i32
  %srblk0_bs = lshr i32 %srblk0_bits, 1
  %srblk0_bx = xor i32 %srblk0_bits, %srblk0_bs
  %srblk0_bm = and i32 %srblk0_bx, 536870912
  %srblk0_big = icmp eq i32 %srblk0_bm, 0
  %srblk0_fl = select i1 %srblk0_big, float 0.000000e+00, float %pdtab_out
  %srblk0_wp = getelementptr inbounds float, ptr %srblk0_buf, i32 %srblk_tick.v
  store float %srblk0_fl, ptr %srblk0_wp, align 4, !alias.scope !0, !noalias !3
  %srblk_tick.n = add i32 %srblk_tick.v, 1
  %srblk_tick.w = and i32 %srblk_tick.n, 63
  store i32 %srblk_tick.w, ptr %srblk_tick, align 4, !alias.scope !0, !noalias !3
  br label %i.inc

i.inc:                                            ; preds = %i.body
  %i.next = add nuw i32 %i.cur, 1
  store i32 %i.next, ptr %i, align 4
  br label %i.check

i.end:                                            ; preds = %i.check
  ret void
}

define i32 @pdlang_ctx_size() {
entry:
  ret i32 288
}

define void @pdlang_init(ptr %ctx, double %sr) {
entry:
  %blocks = alloca [1 x ptr], align 8
  %block0_at = getelementptr inbounds i8, ptr %ctx, i32 0
  %blocks0 = getelementptr inbounds ptr, ptr %blocks, i32 0
  store ptr %block0_at, ptr %blocks0, align 8
  call void @pdlang_init_blocks(ptr %blocks, double %sr)
  ret void
}

define i32 @pdlang_block_info(i32 %0, ptr %1) {
entry:
  %isnull = icmp eq ptr %1, null
  br i1 %isnull, label %null, label %fill

null:                                             ; preds = %entry
  ret i32 1

fill:                                             ; preds = %entry
  switch i32 %0, label %invalid [
    i32 0, label %b
  ]

invalid:                                          ; preds = %fill
  ret i32 1

b:                                                ; preds = %fill
  %bi.f = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 0
  store ptr @bi.0.name, ptr %bi.f, align 8
  %bi.f1 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 1
  store i32 288, ptr %bi.f1, align 4
  %bi.f2 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 2
  store i32 16, ptr %bi.f2, align 4
  %bi.f3 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 3
  store i32 0, ptr %bi.f3, align 4
  %bi.f4 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 4
  store i32 70, ptr %bi.f4, align 4
  %bi.f5 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 5
  store i32 0, ptr %bi.f5, align 4
  ret i32 1
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }

!0 = !{!1}
!1 = !{!"pdlang_process.block0", !2}
!2 = !{!"pdlang_process.ctx-abi"}
!3 = !{!4}
!4 = !{!"pdlang_process.audio", !2}
