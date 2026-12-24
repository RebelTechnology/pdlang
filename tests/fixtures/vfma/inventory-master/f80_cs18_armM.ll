; ModuleID = 'pdlang_graph'
source_filename = "pdlang_graph"
target datalayout = "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
target triple = "thumbv7em-unknown-none-eabihf"

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %b = alloca i64, align 8
  %i = alloca i64, align 8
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
  %floor = call float @llvm.floor.f32(float 2.500000e-01)
  %sub = fsub float 2.500000e-01, %floor
  %sub1 = fsub float %sub, 5.000000e-01
  %unop = call float @llvm.fabs.f32(float %sub1)
  %sub2 = fsub float %unop, 2.500000e-01
  %mul = fmul float %sub2, 6.283190e+00
  %mul3 = fmul float %mul, %mul
  %mul4 = fmul float %mul, %mul3
  %mul5 = fmul float %mul4, %mul3
  %mul6 = fmul float %mul5, %mul3
  %mul7 = fmul float %mul6, %mul3
  %mul8 = fmul float %mul4, 1.666670e-01
  %sub9 = fsub float %mul, %mul8
  %fma = call float @llvm.fma.f32(float %mul5, float 8.333330e-03, float %sub9)
  %mul10 = fmul float %mul6, 1.984130e-04
  %sub11 = fsub float %fma, %mul10
  %fma12 = call float @llvm.fma.f32(float %mul7, float 2.755730e-06, float %sub11)
  %dac_l = fadd float %fma12, 0.000000e+00
  %idx_l = add i64 %block_base, %i.cur
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %idx_r0 = add i64 %block_base, %6
  %idx_r = add i64 %idx_r0, %i.cur
  %gep13 = getelementptr float, ptr %0, i64 %idx_r
  store float 2.500000e-01, ptr %gep13, align 4
  %i.next = add i64 %i.cur, 1
  br label %i.check

i.end:                                            ; preds = %i.check
  %b.next = add i64 %b.cur, 1
  br label %b.check
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.floor.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
