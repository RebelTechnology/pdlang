; ModuleID = 't'
source_filename = "t"

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca i32, align 4
  %b = alloca i64, align 8
  %i = alloca i32, align 4
  %two32_over_sr = fdiv double f0x41F0000000000000, %1
  %freq_scaled = fmul double 4.400000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  store i32 0, ptr %phase_l, align 4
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
  %mul = fmul float %s2, 5.000000e-01
  %dac_l = fadd float %mul, 0.000000e+00
  %idx_l = add i64 %block_base, %i.w
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %dac_r = fadd float %mul, 0.000000e+00
  %idx_r0 = add i64 %block_base, %bs64
  %idx_r = add i64 %idx_r0, %i.w
  %gep1 = getelementptr float, ptr %0, i64 %idx_r
  store float %dac_r, ptr %gep1, align 4
  br label %i.inc

i.inc:                                            ; preds = %i.body
  %i.next = add nuw i32 %i.cur, 1
  store i32 %i.next, ptr %i, align 4
  br label %i.check

i.end:                                            ; preds = %i.check
  br label %b.inc
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
