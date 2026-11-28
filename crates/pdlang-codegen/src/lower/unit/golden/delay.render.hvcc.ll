; ModuleID = 't'
source_filename = "t"


; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca i32, align 4
  %del0_w = alloca i32, align 4
  %delr0_r = alloca i32, align 4
  %b = alloca i64, align 8
  %i = alloca i32, align 4
  %two32_over_sr = fdiv double f0x41F0000000000000, %1
  %freq_scaled = fmul double 4.400000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  store i32 0, ptr %phase_l, align 4
  %del_srf = fptrunc double %1 to float
  %del_sr1k = fdiv float %del_srf, 1.000000e+03
  %del0_n = fmul float %del_sr1k, 1.000000e+02
  %unop = call float @llvm.ceil.f32(float %del0_n)
  %del0_ge1 = fcmp oge float %unop, 1.000000e+00
  %del0_c1 = select i1 %del0_ge1, float %unop, float 1.000000e+00
  %del0_lecap = fcmp ole float %del0_c1, 9.600000e+03
  %del0_sizef = select i1 %del0_lecap, float %del0_c1, float 9.600000e+03
  %del0_size = fptoui float %del0_sizef to i32
  %delr0_d0 = fmul float %del_sr1k, f0x402AAAAB
  %delr0_d = call float @llvm.maxnum.f32(float %delr0_d0, float 1.000000e+00)
  %delr0_le = fcmp ole float %delr0_d, %del0_sizef
  %delr0_dc = select i1 %delr0_le, float %delr0_d, float %del0_sizef
  %delr0_h = fptoui float %delr0_dc to i32
  %delr0_r0 = sub i32 %del0_size, %delr0_h
  store i32 0, ptr %del0_w, align 4
  store i32 %delr0_r0, ptr %delr0_r, align 4
  call void @llvm.memset.p0.i32(ptr align 4 @pdlang_del0_buf, i8 0, i32 38404, i1 false)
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

i.check:                                          ; preds = %i.inc, %b.body
  %i.cur = load i32, ptr %i, align 4
  %i.lt = icmp ult i32 %i.cur, %bs32
  br i1 %i.lt, label %i.body, label %i.end

i.body:                                           ; preds = %i.check
  %i.w = zext i32 %i.cur to i64
  %delr0_r.v = load i32, ptr %delr0_r, align 4
  %delr0_p = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %delr0_r.v
  %delr0_y = load float, ptr %delr0_p, align 4
  %delr0_r_nx = add i32 %delr0_r.v, 1
  %delr0_r_wrap = icmp eq i32 %delr0_r_nx, %del0_size
  %delr0_r_next = select i1 %delr0_r_wrap, i32 0, i32 %delr0_r_nx
  store i32 %delr0_r_next, ptr %delr0_r, align 4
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
  %fma = call float @llvm.fma.f32(float %delr0_y, float 5.000000e-01, float %s2)
  %del0_w.v = load i32, ptr %del0_w, align 4
  %del0_p = getelementptr inbounds float, ptr @pdlang_del0_buf, i32 %del0_w.v
  store float %fma, ptr %del0_p, align 4
  %del0_w_nx = add i32 %del0_w.v, 1
  %del0_w_wrap = icmp eq i32 %del0_w_nx, %del0_size
  %del0_w_next = select i1 %del0_w_wrap, i32 0, i32 %del0_w_nx
  store i32 %del0_w_next, ptr %del0_w, align 4
  %dac_l = fadd float %fma, 0.000000e+00
  %idx_l = add i64 %block_base, %i.w
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %idx_r0 = add i64 %block_base, %bs64
  %idx_r = add i64 %idx_r0, %i.w
  %gep1 = getelementptr float, ptr %0, i64 %idx_r
  store float 0.000000e+00, ptr %gep1, align 4
  br label %i.inc

i.inc:                                            ; preds = %i.body
  %i.next = add nuw i32 %i.cur, 1
  store i32 %i.next, ptr %i, align 4
  br label %i.check

i.end:                                            ; preds = %i.check
  br label %b.inc
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.ceil.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.maxnum.f32(float, float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }
