; ModuleID = 'bad_verify'
source_filename = "bad_verify"

define i32 @h(i32 %a) {
entry:
  %b = add i32 %c, 1
  %c = add i32 %a, 1
  ret i32 %b
}
