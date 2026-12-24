; ModuleID = 'div_zero'
source_filename = "div_zero"

define i32 @g(i32 %a) {
entry:
  %q = sdiv i32 %a, 0
  ret i32 %q
}
