; ModuleID = 'pdlang_graph'
source_filename = "pdlang_graph"
target datalayout = "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
target triple = "thumbv7em-unknown-none-eabihf"

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {
entry:
  %phase_l = alloca i32, align 4
  %czero0_xa = alloca float, align 4
  %czero0_xb = alloca float, align 4
  %b = alloca i64, align 8
  %i = alloca i64, align 8
  %two32_over_sr = fdiv double f0x41F0000000000000, %1
  %freq_scaled = fmul double 3.000000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  store i32 0, ptr %phase_l, align 4
  store float 0.000000e+00, ptr %czero0_xa, align 4
  store float 0.000000e+00, ptr %czero0_xb, align 4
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
  %czero_ea = load float, ptr %czero0_xa, align 4
  store float %s2, ptr %czero0_xa, align 4
  %czero_eb = load float, ptr %czero0_xb, align 4
  store float 0.000000e+00, ptr %czero0_xb, align 4
  %czero_p = fmul float %czero_ea, 0.000000e+00
  %czero_s = call float @llvm.fma.f32(float %czero_eb, float f0x3F666666, float %czero_p)
  %czero_im = fsub float 0.000000e+00, %czero_s
  %czero_q = fmul float %czero_ea, f0x3F666666
  %czero_m = fmul float 0.000000e+00, %czero_eb
  %czero_t = fsub float %czero_m, %czero_q
  %czero_re = fadd float %s2, %czero_t
  %dac_l = fadd float %czero_re, 0.000000e+00
  %idx_l = add i64 %block_base, %i.cur
  %gep = getelementptr float, ptr %0, i64 %idx_l
  store float %dac_l, ptr %gep, align 4
  %dac_r = fadd float %s2, 0.000000e+00
  %idx_r0 = add i64 %block_base, %6
  %idx_r = add i64 %idx_r0, %i.cur
  %gep1 = getelementptr float, ptr %0, i64 %idx_r
  store float %dac_r, ptr %gep1, align 4
  %i.next = add i64 %i.cur, 1
  br label %i.check

i.end:                                            ; preds = %i.check
  %b.next = add i64 %b.cur, 1
  br label %b.check
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
