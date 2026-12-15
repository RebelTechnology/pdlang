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
  %del_srf = fptrunc double %sr to float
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
  %del0_w = getelementptr inbounds i8, ptr %ctx, i32 4
  store i32 0, ptr %del0_w, align 4
  %delr0_r = getelementptr inbounds i8, ptr %ctx, i32 8
  store i32 %delr0_r0, ptr %delr0_r, align 4
  %block1_base = getelementptr inbounds i8, ptr %ctx, i32 12
  %block1_p = getelementptr inbounds ptr, ptr %blocks, i32 1
  %block1_base.v = load ptr, ptr %block1_p, align 4
  store ptr %block1_base.v, ptr %block1_base, align 4
  %del0_buf = getelementptr inbounds i8, ptr %block1_base.v, i32 0
  call void @llvm.memset.p0.i32(ptr align 4 %del0_buf, i8 0, i32 38404, i1 false)
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 20
  store i32 %inc, ptr %osc0_inc, align 4
  %del0_size1 = getelementptr inbounds i8, ptr %ctx, i32 24
  store i32 %del0_size, ptr %del0_size1, align 4
  ret void
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.ceil.f32(float) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare float @llvm.maxnum.f32(float, float) #0

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(argmem: write)
declare void @llvm.memset.p0.i32(ptr writeonly captures(none), i8, i32, i1 immarg) #1

define void @pdlang_process(ptr noalias %ctx, ptr %out, i32 %n) {
entry:
  %out.l.p = getelementptr inbounds ptr, ptr %out, i64 0
  %out.l = load ptr, ptr %out.l.p, align 4
  %out.r.p = getelementptr inbounds ptr, ptr %out, i64 1
  %out.r = load ptr, ptr %out.r.p, align 4
  %block1_base = getelementptr inbounds i8, ptr %ctx, i32 12
  %block1_base.v = load ptr, ptr %block1_base, align 4, !alias.scope !0, !noalias !3
  %phase_l = getelementptr inbounds i8, ptr %ctx, i32 0
  %del0_w = getelementptr inbounds i8, ptr %ctx, i32 4
  %delr0_r = getelementptr inbounds i8, ptr %ctx, i32 8
  %block1_base1 = getelementptr inbounds i8, ptr %ctx, i32 12
  %del0_buf = getelementptr inbounds i8, ptr %block1_base.v, i32 0
  %osc0_inc = getelementptr inbounds i8, ptr %ctx, i32 20
  %del0_size = getelementptr inbounds i8, ptr %ctx, i32 24
  %osc0_inc.v = load i32, ptr %osc0_inc, align 4, !alias.scope !0, !noalias !3
  %del0_size.v = load i32, ptr %del0_size, align 4, !alias.scope !0, !noalias !3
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
  %delr0_r.v = load i32, ptr %delr0_r, align 4, !alias.scope !0, !noalias !3
  %delr0_p = getelementptr inbounds float, ptr %del0_buf, i32 %delr0_r.v
  %delr0_y = load float, ptr %delr0_p, align 4, !alias.scope !6, !noalias !7
  %delr0_r_nx = add i32 %delr0_r.v, 1
  %delr0_r_wrap = icmp eq i32 %delr0_r_nx, %del0_size.v
  %delr0_r_next = select i1 %delr0_r_wrap, i32 0, i32 %delr0_r_nx
  store i32 %delr0_r_next, ptr %delr0_r, align 4, !alias.scope !0, !noalias !3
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
  %fma = call float @llvm.fma.f32(float %delr0_y, float 5.000000e-01, float %s2)
  %del0_w.v = load i32, ptr %del0_w, align 4, !alias.scope !0, !noalias !3
  %del0_p = getelementptr inbounds float, ptr %del0_buf, i32 %del0_w.v
  store float %fma, ptr %del0_p, align 4, !alias.scope !6, !noalias !7
  %del0_w_nx = add i32 %del0_w.v, 1
  %del0_w_wrap = icmp eq i32 %del0_w_nx, %del0_size.v
  %del0_w_next = select i1 %del0_w_wrap, i32 0, i32 %del0_w_nx
  store i32 %del0_w_next, ptr %del0_w, align 4, !alias.scope !0, !noalias !3
  %dac_l = fadd float %fma, 0.000000e+00
  %idx_l = add i64 0, %i.w
  %gep = getelementptr float, ptr %out.l, i64 %idx_l
  store float %dac_l, ptr %gep, align 4, !alias.scope !8, !noalias !9
  %gep2 = getelementptr float, ptr %out.r, i64 %idx_l
  store float 0.000000e+00, ptr %gep2, align 4, !alias.scope !8, !noalias !9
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
  ret i32 38448
}

define void @pdlang_init(ptr %ctx, double %sr) {
entry:
  %blocks = alloca [2 x ptr], align 8
  %block0_at = getelementptr inbounds i8, ptr %ctx, i32 0
  %blocks0 = getelementptr inbounds ptr, ptr %blocks, i32 0
  store ptr %block0_at, ptr %blocks0, align 8
  %block1_at = getelementptr inbounds i8, ptr %ctx, i32 32
  %blocks1 = getelementptr inbounds ptr, ptr %blocks, i32 1
  store ptr %block1_at, ptr %blocks1, align 8
  %heap_at = getelementptr inbounds i8, ptr %ctx, i32 38448
  call void @pdlang_init_blocks(ptr %blocks, double %sr, ptr %heap_at, i32 0) #2
  ret void
}

define i32 @pdlang_block_info(i32 %0, ptr %1) {
entry:
  %isnull = icmp eq ptr %1, null
  br i1 %isnull, label %null, label %fill

null:                                             ; preds = %entry
  ret i32 2

fill:                                             ; preds = %entry
  switch i32 %0, label %invalid [
    i32 0, label %b
    i32 1, label %b1
  ]

invalid:                                          ; preds = %fill
  ret i32 2

b:                                                ; preds = %fill
  %bi.f = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 0
  store ptr @bi.0.name, ptr %bi.f, align 8
  %bi.f2 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 1
  store i32 32, ptr %bi.f2, align 4
  %bi.f3 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 2
  store i32 16, ptr %bi.f3, align 4
  %bi.f4 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 3
  store i32 0, ptr %bi.f4, align 4
  %bi.f5 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 4
  store i32 7, ptr %bi.f5, align 4
  %bi.f6 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 5
  store i32 0, ptr %bi.f6, align 4
  ret i32 2

b1:                                               ; preds = %fill
  %bi.f7 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 0
  store ptr @bi.1.name, ptr %bi.f7, align 8
  %bi.f8 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 1
  store i32 38416, ptr %bi.f8, align 4
  %bi.f9 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 2
  store i32 16, ptr %bi.f9, align 4
  %bi.f10 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 3
  store i32 0, ptr %bi.f10, align 4
  %bi.f11 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 4
  store i32 2, ptr %bi.f11, align 4
  %bi.f12 = getelementptr inbounds nuw { ptr, i32, i32, i32, i32, i32 }, ptr %1, i32 0, i32 5
  store i32 32, ptr %bi.f12, align 4
  ret i32 2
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
  ret i32 96000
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
  tail call void @pdlang_process(ptr %0, ptr %2, i32 %3) #2
  ret void
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nofree nosync nounwind willreturn memory(argmem: write) }
attributes #2 = { noinline }

!0 = !{!1}
!1 = !{!"pdlang_process.block0", !2}
!2 = !{!"pdlang_process.ctx-abi"}
!3 = !{!4, !5}
!4 = !{!"pdlang_process.block1", !2}
!5 = !{!"pdlang_process.audio", !2}
!6 = !{!4}
!7 = !{!1, !5}
!8 = !{!5}
!9 = !{!1, !4}
