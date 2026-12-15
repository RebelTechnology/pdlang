; ModuleID = 't'
source_filename = "t"


; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fma.f32(float, float, float) #0

define void @pdlang_init_blocks(ptr %blocks, double %sr, ptr %heap, i32 %heap_bytes) {
entry:
  %block0_p = getelementptr inbounds ptr, ptr %blocks, i32 0
  %ctx = load ptr, ptr %block0_p, align 4
  %two32_over_sr = fdiv double f0x41F0000000000000, %sr
  %freq_scaled = fmul double 4.400000e+02, %two32_over_sr
  %inc = fptosi double %freq_scaled to i32
  %phase_l = getelementptr inbounds i8, ptr %ctx, i32 0
  store i32 0, ptr %phase_l, align 4
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 4
  store i32 %inc, ptr %osc0_inc, align 4
  ret void
}

define void @pdlang_process(ptr noalias %ctx, ptr %out, i32 %n) {
entry:
  %out.l.p = getelementptr inbounds ptr, ptr %out, i64 0
  %out.l = load ptr, ptr %out.l.p, align 4
  %out.r.p = getelementptr inbounds ptr, ptr %out, i64 1
  %out.r = load ptr, ptr %out.r.p, align 4
  %phase_l = getelementptr inbounds i8, ptr %ctx, i32 0
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 4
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
  %phase = load i32, ptr %phase_l, align 4, !alias.scope !0, !noalias !3
  %phase_sh = lshr i32 %phase, 9
  %phase_or = or i32 %phase_sh, 1065353216
  %phase_f = bitcast i32 %phase_or to float
  %p = fsub float %phase_f, 1.000000e+00
  %phase_next = add i32 %phase, %osc0_inc.v
  store i32 %phase_next, ptr %phase_l, align 4, !alias.scope !0, !noalias !3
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
  %idx_l = add i64 0, %i.w
  %gep = getelementptr float, ptr %out.l, i64 %idx_l
  store float %dac_l, ptr %gep, align 4, !alias.scope !3, !noalias !0
  %dac_r = fadd float %mul, 0.000000e+00
  %gep1 = getelementptr float, ptr %out.r, i64 %idx_l
  store float %dac_r, ptr %gep1, align 4, !alias.scope !3, !noalias !0
  br label %i.inc

i.inc:                                            ; preds = %i.body
  %i.next = add nuw i32 %i.cur, 1
  store i32 %i.next, ptr %i, align 4
  br label %i.check

i.end:                                            ; preds = %i.check
  ret void
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.fabs.f32(float) #0

define i32 @pdlang_ctx_size() {
entry:
  ret i32 16
}

define void @pdlang_init(ptr %ctx, double %sr) {
entry:
  %blocks = alloca [1 x ptr], align 8
  %block0_at = getelementptr inbounds i8, ptr %ctx, i32 0
  %blocks0 = getelementptr inbounds ptr, ptr %blocks, i32 0
  store ptr %block0_at, ptr %blocks0, align 8
  %heap_at = getelementptr inbounds i8, ptr %ctx, i32 16
  call void @pdlang_init_blocks(ptr %blocks, double %sr, ptr %heap_at, i32 0) #1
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
  store i32 16, ptr %bi.f1, align 4
  %bi.f2 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 2
  store i32 16, ptr %bi.f2, align 4
  %bi.f3 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 3
  store i32 0, ptr %bi.f3, align 4
  %bi.f4 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 4
  store i32 2, ptr %bi.f4, align 4
  %bi.f5 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 5
  store i32 0, ptr %bi.f5, align 4
  ret i32 1
}

define i32 @pdlang_num_inputs() {
entry:
  ret i32 0
}

define i32 @pdlang_heap_size() {
entry:
  ret i32 0
}

define i32 @pdlang_heap_stats(ptr %0, ptr %stats) {
entry:
  %field = getelementptr inbounds i32, ptr %stats, i32 0
  store i32 0, ptr %field, align 4
  %field1 = getelementptr inbounds i32, ptr %stats, i32 1
  store i32 0, ptr %field1, align 4
  %field2 = getelementptr inbounds i32, ptr %stats, i32 2
  store i32 0, ptr %field2, align 4
  %field3 = getelementptr inbounds i32, ptr %stats, i32 3
  store i32 0, ptr %field3, align 4
  %field4 = getelementptr inbounds i32, ptr %stats, i32 4
  store i32 0, ptr %field4, align 4
  ret i32 0
}

define i32 @pdlang_ctx_max_sr() {
entry:
  ret i32 2147483647
}

define i32 @pdlang_send(ptr %0, i32 %1, double %2, ptr %3, i32 %4) {
entry:
  ret i32 0
}

define i32 @pdlang_param_info(i32 %0, ptr %1) {
entry:
  ret i32 0
}

define void @pdlang_process_in(ptr %0, ptr %1, ptr %2, i32 %3) {
entry:
  tail call void @pdlang_process(ptr %0, ptr %2, i32 %3) #1
  ret void
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { noinline }

!0 = !{!1}
!1 = !{!"pdlang_process.block0", !2}
!2 = !{!"pdlang_process.ctx-abi"}
!3 = !{!4}
!4 = !{!"pdlang_process.audio", !2}
