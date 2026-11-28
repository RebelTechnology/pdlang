; ModuleID = 't'
source_filename = "t"


; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca [4 x i32], align 4
  %srblk_tick = alloca i32, align 4
  %b = alloca i64, align 8
  %i = alloca i32, align 4
  %pd_inv_sr = fdiv double 1.000000e+00, %1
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
  store i32 0, ptr %phase_l, align 4
  %pdosc_lo0 = getelementptr inbounds i32, ptr %phase_l, i32 1
  store i32 0, ptr %pdosc_lo0, align 4
  %pdosc_steplo0 = getelementptr inbounds i32, ptr %phase_l, i32 2
  store i32 %pdosc_steplo, ptr %pdosc_steplo0, align 4
  %pdosc_cnt0 = getelementptr inbounds i32, ptr %phase_l, i32 3
  store i32 0, ptr %pdosc_cnt0, align 4
  call void @llvm.memset.p0.i32(ptr align 4 @pdlang_srblk0_buf, i8 0, i32 256, i1 false)
  store i32 0, ptr %srblk_tick, align 4
  %bs64 = zext i32 %2 to i64
  %nblk64 = zext i32 %3 to i64
  %two_bs = mul i64 %bs64, 2
  store i64 0, ptr %b, align 4
  br label %b.check

b.check:                                          ; preds = %b.inc, %entry
  %b.cur = load i64, ptr %b, align 4
  %b.lt = icmp ult i64 %b.cur, %nblk64
  br i1 %b.lt, label %b.body, label %b.end

b.body:                                           ; preds = %b.check
  %block_base = mul i64 %b.cur, %two_bs
  store i32 0, ptr %i, align 4
  %bs32 = trunc i64 %bs64 to i32
  br label %i.check

b.inc:                                            ; preds = %i.end
  %b.next = add i64 %b.cur, 1
  store i64 %b.next, ptr %b, align 4
  br label %b.check

b.end:                                            ; preds = %b.check
  ret void

i.check:                                          ; preds = %tr.flush, %tr.end, %b.body
  %i.cur = load i32, ptr %i, align 4
  %i.lt = icmp ult i32 %i.cur, %bs32
  br i1 %i.lt, label %tr.hdr, label %i.end

i.body:                                           ; preds = %i.inc, %tr.hdr
  %i.in = load i32, ptr %i, align 4
  %i.w = zext i32 %i.in to i64
  %srblk_tick.v = load i32, ptr %srblk_tick, align 4
  %srblk0_p = getelementptr inbounds float, ptr @pdlang_srblk0_buf, i32 %srblk_tick.v
  %srblk0_rd = load float, ptr %srblk0_p, align 4
  %dac_l = fadd float %srblk0_rd, 0.000000e+00
  %idx_l = add i64 %block_base, %i.w
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %dac_r = fadd float %srblk0_rd, 0.000000e+00
  %idx_r0 = add i64 %block_base, %bs64
  %idx_r = add i64 %idx_r0, %i.w
  %gep1 = getelementptr float, ptr %0, i64 %idx_r
  store float %dac_r, ptr %gep1, align 4
  %pdosc_slp = getelementptr inbounds i32, ptr %phase_l, i32 2
  %pdosc_steplo.v = load i32, ptr %pdosc_slp, align 4
  %pdosc_lop = getelementptr inbounds i32, ptr %phase_l, i32 1
  %pdosc_phase = load i32, ptr %phase_l, align 4
  %pdosc_plo = load i32, ptr %pdosc_lop, align 4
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
  %pdosc_h1 = add i32 %pdosc_phase, %pdosc_inc
  %pdosc_next = add i32 %pdosc_h1, %pdosc_carry
  store i32 %pdosc_next, ptr %phase_l, align 4
  store i32 %pdosc_lo2, ptr %pdosc_lop, align 4
  %srblk0_bits = bitcast float %pdtab_out to i32
  %srblk0_bs = lshr i32 %srblk0_bits, 1
  %srblk0_bx = xor i32 %srblk0_bits, %srblk0_bs
  %srblk0_bm = and i32 %srblk0_bx, 536870912
  %srblk0_big = icmp eq i32 %srblk0_bm, 0
  %srblk0_fl = select i1 %srblk0_big, float 0.000000e+00, float %pdtab_out
  %srblk0_wp = getelementptr inbounds float, ptr @pdlang_srblk0_buf, i32 %srblk_tick.v
  store float %srblk0_fl, ptr %srblk0_wp, align 4
  %srblk_tick.n = add i32 %srblk_tick.v, 1
  %srblk_tick.w = and i32 %srblk_tick.n, 63
  store i32 %srblk_tick.w, ptr %srblk_tick, align 4
  br label %i.inc

i.inc:                                            ; preds = %i.body
  %i.next = add nuw i32 %i.in, 1
  store i32 %i.next, ptr %i, align 4
  %tr.more = icmp ult i32 %i.next, %tr.jend
  br i1 %tr.more, label %i.body, label %tr.end

i.end:                                            ; preds = %i.check
  br label %b.inc

tr.hdr:                                           ; preds = %i.check
  %tr.oscnp = getelementptr inbounds i32, ptr %phase_l, i32 3
  %tr.pos = load i32, ptr %tr.oscnp, align 4
  %tr.rem = sub i32 64, %tr.pos
  %tr.jb = add i32 %i.cur, %tr.rem
  %tr.jlt = icmp ult i32 %tr.jb, %bs32
  %tr.jend = select i1 %tr.jlt, i32 %tr.jb, i32 %bs32
  br label %i.body

tr.end:                                           ; preds = %i.inc
  %tr.len = sub i32 %tr.jend, %i.cur
  %tr.pend = add i32 %tr.pos, %tr.len
  %tr.tend = icmp eq i32 %tr.pend, 64
  %tr.n = select i1 %tr.tend, i32 0, i32 %tr.pend
  %tr.oscnp2 = getelementptr inbounds i32, ptr %phase_l, i32 3
  store i32 %tr.n, ptr %tr.oscnp2, align 4
  br i1 %tr.tend, label %tr.flush, label %i.check

tr.flush:                                         ; preds = %tr.end
  %pdosc_tr_lop = getelementptr inbounds i32, ptr %phase_l, i32 1
  %pdosc_tr_hi = load i32, ptr %phase_l, align 4
  %pdosc_tr_lo = load i32, ptr %pdosc_tr_lop, align 4
  %pdosc_tr_gt = icmp ugt i32 %pdosc_tr_lo, 1024
  %pdosc_tr_eq = icmp eq i32 %pdosc_tr_lo, 1024
  %pdosc_tr_odd = trunc i32 %pdosc_tr_hi to i1
  %pdosc_tr_tieup = and i1 %pdosc_tr_eq, %pdosc_tr_odd
  %pdosc_tr_up = or i1 %pdosc_tr_gt, %pdosc_tr_tieup
  %pdosc_tr_upi = zext i1 %pdosc_tr_up to i32
  %pdosc_tr_rnd = add i32 %pdosc_tr_hi, %pdosc_tr_upi
  store i32 %pdosc_tr_rnd, ptr %phase_l, align 4
  store i32 0, ptr %pdosc_tr_lop, align 4
  br label %i.check
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.copysign.f32(float, float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }
