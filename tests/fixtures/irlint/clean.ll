; ModuleID = 'clean'
source_filename = "clean"

define void @f(ptr %p, i32 %a, i32 %b) {
entry:
  %nz = icmp eq i32 %b, 0
  br i1 %nz, label %done, label %div

div:
  %q = sdiv i32 %a, %b
  store i32 %q, ptr %p, align 4
  br label %done

done:
  ret void
}
