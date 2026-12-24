source_filename = "preds"

define i64 @f(i64 %n, i32 %k) {
v1:
  br label %v2

v2: ; preds = %v1, %v3, %v4
  %v5 = phi i64 [ 0, %v1 ], [ %v6, %v3 ], [ %v7, %v4 ]
  %v8 = phi i64 [ 7, %v1 ], [ %v9, %v3 ], [ %v10, %v4 ]
  %v11 = icmp ult i64 %v5, %n
  br i1 %v11, label %v12, label %v13

v12: ; preds = %v2
  %v14 = and i64 %v5, 1
  %v15 = icmp eq i64 %v14, 0
  br i1 %v15, label %v3, label %v4

v3: ; preds = %v12
  %v6 = add i64 %v5, 1
  %v9 = add i64 %v8, %v5
  br label %v2

v4: ; preds = %v12
  %v7 = add i64 %v5, 3
  %v10 = mul i64 %v8, 3
  br label %v2

v13: ; preds = %v2
  switch i32 %k, label %v16 [
    i32 0, label %v17
    i32 1, label %v17
  ]

v17: ; preds = %v13, %v13
  br label %v16

v16: ; preds = %v13, %v17
  %v18 = phi i64 [ %v5, %v13 ], [ %v8, %v17 ]
  ret i64 %v18
}
