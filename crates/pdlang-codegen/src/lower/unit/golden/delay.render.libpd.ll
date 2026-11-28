; ModuleID = 't'
source_filename = "t"


; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca [4 x i32], align 4
  %del0_w = alloca i32, align 4
  %delr0_r = alloca i32, align 4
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
  %del_srf = fptrunc double %1 to float
  %del_sr1k = fdiv float %del_srf, 1.000000e+03
  %pdel0_msr = fmul float 1.000000e+02, %del_srf
  %pdel0_n = fmul float %pdel0_msr, 1.000000e-03
  %pdel0_ni = fptosi float %pdel0_n to i32
  %pdel0_gt1 = icmp sgt i32 %pdel0_ni, 1
  %pdel0_n1 = select i1 %pdel0_gt1, i32 %pdel0_ni, i32 1
  %pdel0_n3 = add i32 %pdel0_n1, 3
  %pdel0_n4 = and i32 %pdel0_n3, -4
  %pdel0_s = add i32 %pdel0_n4, 66
  %pdel0_lecap = icmp ule i32 %pdel0_s, 9666
  %pdel0_size = select i1 %pdel0_lecap, i32 %pdel0_s, i32 9666
  %pdel0_sizef = uitofp i32 %pdel0_size to float
  %pdelr0_sr64 = fpext float %del_srf to double
  %pdelr0_srms64 = fmul double %pdelr0_sr64, 1.000000e-03
  %pdelr0_srms = fptrunc double %pdelr0_srms64 to float
  %pdelr0_y = fmul float %pdelr0_srms, f0x402AAAAB
  %pdelr0_y0 = call float @llvm.maxnum.f32(float %pdelr0_y, float 0.000000e+00)
  %pdelr0_yc = call float @llvm.minnum.f32(float %pdelr0_y0, float f0x4B800000)
  %unop = call float @llvm.trunc.f32(float %pdelr0_yc)
  %pdelr0_fr = fsub float %pdelr0_yc, %unop
  %pdelr0_up = fcmp oge float %pdelr0_fr, 5.000000e-01
  %pdelr0_ti = fptoui float %unop to i32
  %pdelr0_upi = zext i1 %pdelr0_up to i32
  %pdelr0_r = add i32 %pdelr0_ti, %pdelr0_upi
  %pdelr0_cn = sub i32 %pdel0_size, 2
  %pdelr0_ge = icmp uge i32 %pdelr0_r, 64
  %pdelr0_d1 = select i1 %pdelr0_ge, i32 %pdelr0_r, i32 64
  %pdelr0_le = icmp ule i32 %pdelr0_d1, %pdelr0_cn
  %pdelr0_d = select i1 %pdelr0_le, i32 %pdelr0_d1, i32 %pdelr0_cn
  %pdelr0_z = icmp eq i32 %pdelr0_d, 0
  %pdelr0_sd = sub i32 %pdel0_size, %pdelr0_d
  %pdelr0_r0 = select i1 %pdelr0_z, i32 0, i32 %pdelr0_sd
  store i32 0, ptr %del0_w, align 4
  store i32 %pdelr0_r0, ptr %delr0_r, align 4
  call void @llvm.memset.p0.i32(ptr align 4 @pdlang_del0_buf, i8 0, i32 38688, i1 false)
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
  %delr0_r.v = load i32, ptr %delr0_r, align 4
  %delr0_p = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %delr0_r.v
  %delr0_y = load float, ptr %delr0_p, align 4
  %delr0_r_nx = add i32 %delr0_r.v, 1
  %delr0_r_wrap = icmp eq i32 %delr0_r_nx, %pdel0_size
  %delr0_r_next = select i1 %delr0_r_wrap, i32 0, i32 %delr0_r_nx
  store i32 %delr0_r_next, ptr %delr0_r, align 4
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
  %mul = fmul float %delr0_y, 5.000000e-01
  %add = fadd float %pdtab_out, %mul
  %del0_w.v = load i32, ptr %del0_w, align 4
  %del0_p = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %del0_w.v
  store float %add, ptr %del0_p, align 4
  %del0_w_nx = add i32 %del0_w.v, 1
  %del0_w_wrap = icmp eq i32 %del0_w_nx, %pdel0_size
  %del0_w_next = select i1 %del0_w_wrap, i32 0, i32 %del0_w_nx
  store i32 %del0_w_next, ptr %del0_w, align 4
  %dac_l = fadd float %add, 0.000000e+00
  %idx_l = add i64 %block_base, %i.w
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %idx_r0 = add i64 %block_base, %bs64
  %idx_r = add i64 %idx_r0, %i.w
  %gep1 = getelementptr float, ptr %0, i64 %idx_r
  store float 0.000000e+00, ptr %gep1, align 4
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

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.maxnum.f32(float, float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.minnum.f32(float, float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.trunc.f32(float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }
