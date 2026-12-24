; ModuleID = 'preds_b'
source_filename = "preds"

define i64 @f(i64 %n, i32 %k) {
entry:
  br label %head

head:                                             ; preds = %entry, %latch1, %latch2
  %i = phi i64 [ 0, %entry ], [ %i1, %latch1 ], [ %i2, %latch2 ]
  %s = phi i64 [ 7, %entry ], [ %s1, %latch1 ], [ %s2, %latch2 ]
  %c = icmp ult i64 %i, %n
  br i1 %c, label %body, label %exit

body:                                             ; preds = %head
  %odd = and i64 %i, 1
  %t = icmp eq i64 %odd, 0
  br i1 %t, label %latch1, label %latch2

latch1:                                           ; preds = %body
  %i1 = add i64 %i, 1
  %s1 = add i64 %s, %i
  br label %head

latch2:                                           ; preds = %body
  %i2 = add i64 %i, 3
  %s2 = mul i64 %s, 3
  br label %head

exit:                                             ; preds = %head
  switch i32 %k, label %done [
    i32 0, label %two
    i32 1, label %two
  ]

two:                                              ; preds = %exit, %exit
  br label %done

done:                                             ; preds = %exit, %two
  %r = phi i64 [ %i, %exit ], [ %s, %two ]
  ret i64 %r
}
