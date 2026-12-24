; ModuleID = 'pdlang_graph'
source_filename = "pdlang_graph"
target datalayout = "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
target triple = "thumbv7em-unknown-none-eabihf"

@pdlang_del0_buf = internal global [2401 x float] zeroinitializer, align 16

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca i32, align 4
  %del0_w = alloca i32, align 4
  %del0_th = alloca i32, align 4
  %ctl_now = alloca i32, align 4
  %ctl_ev = alloca i32, align 4
  %b = alloca i64, align 8
  %i = alloca i64, align 8
  %two32_over_sr = fdiv double f0x41F0000000000000, %1
  %freq_scaled = fmul double 3.300000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  store i32 0, ptr %phase_l, align 4
  %del_srf = fptrunc double %1 to float
  %del_sr1k = fdiv float %del_srf, 1.000000e+03
  %del0_n = fmul float %del_sr1k, 5.000000e+01
  %unop = call float @llvm.ceil.f32(float %del0_n)
  %del0_ge1 = fcmp oge float %unop, 1.000000e+00
  %del0_c1 = select i1 %del0_ge1, float %unop, float 1.000000e+00
  %del0_lecap = fcmp ole float %del0_c1, 2.400000e+03
  %del0_sizef = select i1 %del0_lecap, float %del0_c1, float 2.400000e+03
  %del0_size = fptoui float %del0_sizef to i32
  store i32 0, ptr %del0_w, align 4
  call void @llvm.memset.p0.i32(ptr align 16 @pdlang_del0_buf, i8 0, i32 9604, i1 false)
  store i32 0, ptr %del0_th, align 4
  %del0_szf = uitofp i32 %del0_size to float
  %del0_szm1 = fsub float %del0_szf, 1.000000e+00
  store i32 0, ptr %ctl_now, align 4
  store i32 0, ptr %ctl_ev, align 4
  %bs64 = zext i32 %2 to i64
  %two_bs = mul i64 %bs64, 2
  br label %b.check

b.check:                                          ; preds = %i.end, %entry
  %b.next.sink = phi i64 [ %b.next, %i.end ], [ 0, %entry ]
  %4 = zext i32 %3 to i64
  store i64 %b.next.sink, ptr %b, align 4
  %b.cur = load i64, ptr %b, align 4
  %b.lt = icmp ult i64 %b.cur, %4
  br i1 %b.lt, label %b.body, label %b.end

b.body:                                           ; preds = %b.check
  %block_base = mul i64 %b.cur, %two_bs
  br label %i.check

b.end:                                            ; preds = %b.check
  ret void

i.check:                                          ; preds = %i.body, %b.body
  %i.next.sink = phi i64 [ %i.next, %i.body ], [ 0, %b.body ]
  %5 = zext i32 %2 to i64
  store i64 %i.next.sink, ptr %i, align 4
  %i.cur = load i64, ptr %i, align 4
  %i.lt = icmp ult i64 %i.cur, %5
  br i1 %i.lt, label %i.body, label %i.end

i.body:                                           ; preds = %i.check
  %6 = zext i32 %2 to i64
  %ctl_now.v = load i32, ptr %ctl_now, align 4
  %ctl_now.next = add i32 %ctl_now.v, 1
  store i32 %ctl_now.next, ptr %ctl_now, align 4
  %phase = load i32, ptr %phase_l, align 4
  %phase_sh = lshr i32 %phase, 9
  %phase_or = or i32 %phase_sh, 1065353216
  %phase_f = bitcast i32 %phase_or to float
  %p = fsub float %phase_f, 1.000000e+00
  %phase_next = add i32 %phase, %inc
  store i32 %phase_next, ptr %phase_l, align 4
  %pm = fsub float %p, 5.000000e-01
  %absf = call float @llvm.fabs.f32(float %pm)
  %y = fsub float %absf, 2.500000e-01
  %x = fmul float %y, f0x40C90FDB
  %x2 = fmul float %x, %x
  %x3 = fmul float %x, %x2
  %x5 = fmul float %x3, %x2
  %s1 = call float @llvm.fma.f32(float %x3, float f0xBE2AAAAB, float %x)
  %s2 = call float @llvm.fma.f32(float %x5, float f0x3C005762, float %s1)
  %del0_w.v = load i32, ptr %del0_w, align 4
  %del0_p = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %del0_w.v
  store float %s2, ptr %del0_p, align 4
  %del0_th.v = load i32, ptr %del0_th, align 4
  %del0_h = add i32 %del0_w.v, 1
  store i32 %del0_h, ptr %del0_th, align 4
  %del0_w0 = icmp eq i32 %del0_w.v, 0
  %del0_lapped = icmp ne i32 %del0_th.v, 0
  %del0_mdue = and i1 %del0_w0, %del0_lapped
  %del0_w_nx = add i32 %del0_w.v, 1
  %del0_w_wrap = icmp eq i32 %del0_w_nx, %del0_size
  %del0_w_next = select i1 %del0_w_wrap, i32 0, i32 %del0_w_nx
  store i32 %del0_w_next, ptr %del0_w, align 4
  %vd1_th = load i32, ptr %del0_th, align 4
  %vd1_h = uitofp i32 %vd1_th to float
  %vd1_a0 = fadd float %vd1_h, -1.000000e+00
  %vd1_d = fmul float 3.500000e+00, %del_sr1k
  %vd1_dmin = call float @llvm.minnum.f32(float %vd1_d, float %del0_szm1)
  %vd1_dmax = call float @llvm.maxnum.f32(float %vd1_dmin, float 0.000000e+00)
  %vd1_x = fsub float %vd1_a0, %vd1_dmax
  %floor = call float @llvm.floor.f32(float %vd1_x)
  %vd1_lt = fcmp olt float %floor, 0.000000e+00
  %vd1_wv = select i1 %vd1_lt, float %del0_szf, float 0.000000e+00
  %vd1_idxf = fadd float %floor, %vd1_wv
  %vd1_i = fptosi float %vd1_idxf to i32
  %vd1_i1 = add i32 %vd1_i, 1
  %vd1_pb = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd1_i1
  %vd1_pa = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd1_i
  %vd1_b = load float, ptr %vd1_pb, align 4
  %vd1_a = load float, ptr %vd1_pa, align 4
  %vd1_diff = fsub float %vd1_b, %vd1_a
  %vd1_frac = fsub float %vd1_x, %floor
  %vd1_y = call float @llvm.fma.f32(float %vd1_diff, float %vd1_frac, float %vd1_a)
  %vd2_th = load i32, ptr %del0_th, align 4
  %vd2_h = uitofp i32 %vd2_th to float
  %vd2_a0 = fadd float %vd2_h, -1.000000e+00
  %vd2_d = fmul float 0.000000e+00, %del_sr1k
  %vd2_dmin = call float @llvm.minnum.f32(float %vd2_d, float %del0_szm1)
  %vd2_dmax = call float @llvm.maxnum.f32(float %vd2_dmin, float 0.000000e+00)
  %vd2_x = fsub float %vd2_a0, %vd2_dmax
  %floor1 = call float @llvm.floor.f32(float %vd2_x)
  %vd2_lt = fcmp olt float %floor1, 0.000000e+00
  %vd2_wv = select i1 %vd2_lt, float %del0_szf, float 0.000000e+00
  %vd2_idxf = fadd float %floor1, %vd2_wv
  %vd2_i = fptosi float %vd2_idxf to i32
  %vd2_i1 = add i32 %vd2_i, 1
  %vd2_pb = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd2_i1
  %vd2_pa = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd2_i
  %vd2_b = load float, ptr %vd2_pb, align 4
  %vd2_a = load float, ptr %vd2_pa, align 4
  %vd2_diff = fsub float %vd2_b, %vd2_a
  %vd2_frac = fsub float %vd2_x, %floor1
  %vd2_y = call float @llvm.fma.f32(float %vd2_diff, float %vd2_frac, float %vd2_a)
  %vd0_th = load i32, ptr %del0_th, align 4
  %vd0_h = uitofp i32 %vd0_th to float
  %vd0_a0 = fadd float %vd0_h, -1.000000e+00
  %vd0_d = fmul float 0.000000e+00, %del_sr1k
  %vd0_dmin = call float @llvm.minnum.f32(float %vd0_d, float %del0_szm1)
  %vd0_dmax = call float @llvm.maxnum.f32(float %vd0_dmin, float 0.000000e+00)
  %vd0_x = fsub float %vd0_a0, %vd0_dmax
  %floor2 = call float @llvm.floor.f32(float %vd0_x)
  %vd0_lt = fcmp olt float %floor2, 0.000000e+00
  %vd0_wv = select i1 %vd0_lt, float %del0_szf, float 0.000000e+00
  %vd0_idxf = fadd float %floor2, %vd0_wv
  %vd0_i = fptosi float %vd0_idxf to i32
  %vd0_i1 = add i32 %vd0_i, 1
  %vd0_pb = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd0_i1
  %vd0_pa = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %vd0_i
  %vd0_b = load float, ptr %vd0_pb, align 4
  %vd0_a = load float, ptr %vd0_pa, align 4
  %vd0_diff = fsub float %vd0_b, %vd0_a
  %vd0_frac = fsub float %vd0_x, %floor2
  %vd0_y = call float @llvm.fma.f32(float %vd0_diff, float %vd0_frac, float %vd0_a)
  %sub = fsub float %vd0_y, %vd1_y
  %dac_l = fadd float %sub, 0.000000e+00
  %idx_l = add i64 %block_base, %i.cur
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %dac_r = fadd float %vd2_y, 0.000000e+00
  %idx_r0 = add i64 %block_base, %6
  %idx_r = add i64 %idx_r0, %i.cur
  %gep3 = getelementptr float, ptr %0, i64 %idx_r
  store float %dac_r, ptr %gep3, align 4
  %vdm0_pm = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %del0_size
  %vdm0_v0 = load float, ptr @pdlang_del0_buf, align 4
  %vdm0_vm = load float, ptr %vdm0_pm, align 4
  %vdm0_nv = select i1 %del0_mdue, float %vdm0_v0, float %vdm0_vm
  store float %vdm0_nv, ptr %vdm0_pm, align 4
  %i.next = add i64 %i.cur, 1
  br label %i.check

i.end:                                            ; preds = %i.check
  %b.next = add i64 %b.cur, 1
  br label %b.check
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.ceil.f32(float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.minnum.f32(float, float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.maxnum.f32(float, float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.floor.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }
