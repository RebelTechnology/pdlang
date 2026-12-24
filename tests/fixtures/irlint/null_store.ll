; ModuleID = 'null_store'
source_filename = "null_store"

define void @f(ptr %p) {
entry:
  store float 1.000000e+00, ptr null, align 4
  ret void
}
