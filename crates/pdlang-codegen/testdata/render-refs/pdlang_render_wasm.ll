; ModuleID = 'pdlang_graph'
source_filename = "pdlang_graph"
target datalayout = "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
target triple = "wasm32-unknown-unknown"

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

; Function Attrs: nounwind
define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) #1 {
entry:
  %phase_l = alloca i32, align 4
  %phase_r = alloca i32, align 4
  %b = alloca i64, align 8
  %i = alloca i32, align 4
  %two32_over_sr = fdiv double f0x41F0000000000000, %1
  %freq_scaled = fmul double 4.400000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  %two32_over_sr1 = fdiv double f0x41F0000000000000, %1
  %freq_scaled2 = fmul double 8.800000e+02, %two32_over_sr1
  %inc3 = fptosi double %freq_scaled2 to i32
  store i32 0, ptr %phase_l, align 4
  store i32 0, ptr %phase_r, align 4
  %bs64 = zext i32 %2 to i64
  %nblk64 = zext i32 %3 to i64
  %two_bs = mul i64 %bs64, 2
  store i64 0, ptr %b, align 4
  br label %b.check

b.check:                                          ; preds = %i.end, %entry
  %b.cur = load i64, ptr %b, align 4
  %b.lt = icmp ult i64 %b.cur, %nblk64
  br i1 %b.lt, label %b.body, label %b.end

b.body:                                           ; preds = %b.check
  %block_base = mul i64 %b.cur, %two_bs
  store i32 0, ptr %i, align 4
  %bs32 = trunc i64 %bs64 to i32
  br label %i.check

b.end:                                            ; preds = %b.check
  ret void

i.check:                                          ; preds = %i.body, %b.body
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
  %dac_l = fadd float %s2, 0.000000e+00
  %idx_l = add i64 %block_base, %i.w
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %phase4 = load i32, ptr %phase_r, align 4
  %phase_sh5 = lshr i32 %phase4, 9
  %phase_or6 = or i32 %phase_sh5, 1065353216
  %phase_f7 = bitcast i32 %phase_or6 to float
  %p8 = fsub float %phase_f7, 1.000000e+00
  %phase_next9 = add i32 %phase4, %inc3
  store i32 %phase_next9, ptr %phase_r, align 4
  %pm10 = fsub float %p8, 5.000000e-01
  %absf11 = call float @llvm.fabs.f32(float %pm10)
  %y12 = fsub float %absf11, 2.500000e-01
  %x13 = fmul float %y12, f0x40C90FDB
  %x214 = fmul float %x13, %x13
  %x315 = fmul float %x13, %x214
  %x516 = fmul float %x315, %x214
  %s117 = call float @llvm.fma.f32(float %x315, float f0xBE2AAAAB, float %x13)
  %s218 = call float @llvm.fma.f32(float %x516, float f0x3C005762, float %s117)
  %dac_r = fadd float %s218, 0.000000e+00
  %idx_r0 = add i64 %block_base, %bs64
  %idx_r = add i64 %idx_r0, %i.w
  %gep19 = getelementptr float, ptr %0, i64 %idx_r
  store float %dac_r, ptr %gep19, align 4
  %i.next = add nuw i32 %i.cur, 1
  store i32 %i.next, ptr %i, align 4
  br label %i.check

i.end:                                            ; preds = %i.check
  %b.next = add i64 %b.cur, 1
  store i64 %b.next, ptr %b, align 4
  br label %b.check
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) "target-features"="-atomics,+bulk-memory,+bulk-memory-opt,+call-indirect-overlong,-exception-handling,-extended-const,-fp16,-gc,-multimemory,+multivalue,+mutable-globals,+nontrapping-fptoint,+reference-types,-relaxed-atomics,-relaxed-simd,+sign-ext,-simd128,-tail-call,-wide-arithmetic" }
attributes #1 = { nounwind "target-features"="-atomics,+bulk-memory,+bulk-memory-opt,+call-indirect-overlong,-exception-handling,-extended-const,-fp16,-gc,-multimemory,+multivalue,+mutable-globals,+nontrapping-fptoint,+reference-types,-relaxed-atomics,-relaxed-simd,+sign-ext,-simd128,-tail-call,-wide-arithmetic" }

!llvm.module.flags = !{!0, !1, !2, !3, !4, !5, !6, !7}

!0 = !{i32 1, !"wasm-feature-bulk-memory", i32 43}
!1 = !{i32 1, !"wasm-feature-bulk-memory-opt", i32 43}
!2 = !{i32 1, !"wasm-feature-call-indirect-overlong", i32 43}
!3 = !{i32 1, !"wasm-feature-multivalue", i32 43}
!4 = !{i32 1, !"wasm-feature-mutable-globals", i32 43}
!5 = !{i32 1, !"wasm-feature-nontrapping-fptoint", i32 43}
!6 = !{i32 1, !"wasm-feature-reference-types", i32 43}
!7 = !{i32 1, !"wasm-feature-sign-ext", i32 43}
