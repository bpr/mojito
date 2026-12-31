builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier two_of_an_interior, mojito_symbol: builtin.string "two_of_an_interior", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !0;
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        r0_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !3;
        r10_v4 = mojito.loans_establish (s1_v1, s0_v0, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !4;
        r11_v5 = mojito.loans_establish (s2_v2, s0_v0, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !5;
        r12_v6 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !6;
        r13_v7 = lit.ref_load (s2_v2) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !7;
        hlcf.return r0_v3
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier whole_beside_an_interior, mojito_symbol: builtin.string "whole_beside_an_interior", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        s0_v8 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !8;
        s1_v9 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !9;
        s2_v10 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !10;
        r0_v11 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !11;
        r10_v12 = mojito.loans_establish (s1_v9, s0_v8) [] [mojito_loans: mojito.loans <[<false, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !12;
        r11_v13 = mojito.loans_establish (s2_v10, s0_v8, s0_v8) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !13;
        r12_v14 = lit.ref_load (s1_v9) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !14;
        r13_v15 = lit.ref_load (s2_v10) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !15;
        hlcf.return r0_v11
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier interior_beside_a_whole, mojito_symbol: builtin.string "interior_beside_a_whole", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        s0_v16 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !16;
        s1_v17 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !17;
        s2_v18 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !18;
        r0_v19 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !19;
        r10_v20 = mojito.loans_establish (s1_v17, s0_v16, s0_v16) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !20;
        r11_v21 = mojito.loans_establish (s2_v18, s0_v16) [] [mojito_loans: mojito.loans <[<false, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !21;
        r12_v22 = lit.ref_load (s1_v17) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !22;
        r13_v23 = lit.ref_load (s2_v18) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !23;
        hlcf.return r0_v19
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier shared_whole_beside_an_interior, mojito_symbol: builtin.string "shared_whole_beside_an_interior", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1():
        s0_v24 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !24;
        s1_v25 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !25;
        s2_v26 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !26;
        r0_v27 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !27;
        r10_v28 = mojito.loans_establish (s1_v25, s0_v24) [] [mojito_loans: mojito.loans <[<false, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !28;
        r11_v29 = mojito.loans_establish (s2_v26, s0_v24, s0_v24) [] [mojito_loans: mojito.loans <[<false, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !29;
        r12_v30 = lit.ref_load (s1_v25) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !30;
        r13_v31 = lit.ref_load (s2_v26) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !31;
        hlcf.return r0_v27
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier two_mutable, mojito_symbol: builtin.string "two_mutable", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1():
        s0_v32 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !32;
        s1_v33 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !33;
        s2_v34 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !34;
        r0_v35 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !35;
        r10_v36 = mojito.loans_establish (s1_v33, s0_v32) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !36;
        r11_v37 = mojito.loans_establish (s2_v34, s0_v32) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !37;
        r12_v38 = lit.ref_load (s1_v33) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !38;
        r13_v39 = lit.ref_load (s2_v34) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !39;
        hlcf.return r0_v35
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier store_to_the_owner, mojito_symbol: builtin.string "store_to_the_owner", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block7v1():
        s0_v40 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !40;
        s1_v41 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !41;
        s2_v42 = lit.var_decl () [] [mojito_var: mojito.var <"second", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !42;
        r0_v43 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !43;
        r10_v44 = mojito.loans_establish (s1_v41, s0_v40) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !44;
        r11_v45 = lit.ref_load (s2_v42) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !45;
        lit.ref_store (r11_v45, s0_v40) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.struct <"S" []>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r12_v46 = lit.ref_load (s1_v41) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !46;
        hlcf.return r0_v43
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier moved_after_the_last_read, mojito_symbol: builtin.string "moved_after_the_last_read", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block8v1():
        s0_v47 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !47;
        s1_v48 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !48;
        r0_v49 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !49;
        r9_v50 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !50;
        r10_v51 = mojito.loans_establish (s1_v48, s0_v47) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !51;
        r12_v52 = lit.ref_load (s1_v48) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !52;
        hlcf.if (r9_v50) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block9v1():
            r11_v53 = lit.load_consume (s0_v47) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !53;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block10v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return r0_v49
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier moved_in_a_try, mojito_symbol: builtin.string "moved_in_a_try", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1():
        s0_v54 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !54;
        s1_v55 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !55;
        r0_v56 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !56;
        r10_v57 = mojito.loans_establish (s1_v55, s0_v54) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !57;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Absent]>]: <() -> ()>
        {
          ^block12v1():
            r11_v59 = lit.load_consume (s0_v54) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !58;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block13v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block14v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block15v1():
            hlcf.unreachable () [] []: <() -> ()>
        };
        r12_v58 = lit.ref_load (s1_v55) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !59;
        hlcf.return r0_v56
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier read_before_the_loop, mojito_symbol: builtin.string "read_before_the_loop", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block16v1():
        s0_v60 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !60;
        s1_v61 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !61;
        r0_v62 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !62;
        r9_v63 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !63;
        r10_v64 = mojito.loans_establish (s1_v61, s0_v60) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !64;
        r12_v65 = lit.ref_load (s1_v61) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !65;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block17v1():
            hlcf.if (r9_v63) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block18v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            }
            
            {
              ^block19v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.if (r9_v63) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block20v1():
                r11_v66 = lit.load_consume (s0_v60) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !66;
                lit.ref_store (r11_v66, s0_v60) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"S" []>), false>]: <(lit.struct <"S" []>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block21v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        };
        hlcf.return r0_v62
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier read_by_a_case_not_reached, mojito_symbol: builtin.string "read_by_a_case_not_reached", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block22v1():
        s0_v67 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !67;
        s1_v68 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !68;
        r0_v69 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !69;
        r10_v70 = mojito.loans_establish (s1_v68, s0_v67) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !70;
        r11_v71 = lit.load_consume (s0_v67) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !71;
        hlcf.match () [] []: <() -> ()>
        {
          ^block23v1():
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block24v1():
            hlcf.match_complete () [] []: <() -> ()>
        }
        
        {
          ^block25v1():
            r12_v72 = lit.ref_load (s1_v68) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !72;
            hlcf.match_complete () [] []: <() -> ()>
        };
        hlcf.return r0_v69
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier read_by_a_handler_not_reached, mojito_symbol: builtin.string "read_by_a_handler_not_reached", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block26v1():
        s0_v73 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !73;
        s1_v74 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !74;
        r0_v75 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !75;
        r10_v76 = mojito.loans_establish (s1_v74, s0_v73) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !76;
        r11_v77 = lit.load_consume (s0_v73) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !77;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Absent]>]: <() -> ()>
        {
          ^block27v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block28v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block29v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block30v1():
            r12_v78 = lit.ref_load (s1_v74) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !78;
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return r0_v75
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [s2]]
!3 = [builtin_given_names = builtin.given_names [r0]]
!4 = [builtin_given_names = builtin.given_names [r10]]
!5 = [builtin_given_names = builtin.given_names [r11]]
!6 = [builtin_given_names = builtin.given_names [r12]]
!7 = [builtin_given_names = builtin.given_names [r13]]
!8 = [builtin_given_names = builtin.given_names [s0]]
!9 = [builtin_given_names = builtin.given_names [s1]]
!10 = [builtin_given_names = builtin.given_names [s2]]
!11 = [builtin_given_names = builtin.given_names [r0]]
!12 = [builtin_given_names = builtin.given_names [r10]]
!13 = [builtin_given_names = builtin.given_names [r11]]
!14 = [builtin_given_names = builtin.given_names [r12]]
!15 = [builtin_given_names = builtin.given_names [r13]]
!16 = [builtin_given_names = builtin.given_names [s0]]
!17 = [builtin_given_names = builtin.given_names [s1]]
!18 = [builtin_given_names = builtin.given_names [s2]]
!19 = [builtin_given_names = builtin.given_names [r0]]
!20 = [builtin_given_names = builtin.given_names [r10]]
!21 = [builtin_given_names = builtin.given_names [r11]]
!22 = [builtin_given_names = builtin.given_names [r12]]
!23 = [builtin_given_names = builtin.given_names [r13]]
!24 = [builtin_given_names = builtin.given_names [s0]]
!25 = [builtin_given_names = builtin.given_names [s1]]
!26 = [builtin_given_names = builtin.given_names [s2]]
!27 = [builtin_given_names = builtin.given_names [r0]]
!28 = [builtin_given_names = builtin.given_names [r10]]
!29 = [builtin_given_names = builtin.given_names [r11]]
!30 = [builtin_given_names = builtin.given_names [r12]]
!31 = [builtin_given_names = builtin.given_names [r13]]
!32 = [builtin_given_names = builtin.given_names [s0]]
!33 = [builtin_given_names = builtin.given_names [s1]]
!34 = [builtin_given_names = builtin.given_names [s2]]
!35 = [builtin_given_names = builtin.given_names [r0]]
!36 = [builtin_given_names = builtin.given_names [r10]]
!37 = [builtin_given_names = builtin.given_names [r11]]
!38 = [builtin_given_names = builtin.given_names [r12]]
!39 = [builtin_given_names = builtin.given_names [r13]]
!40 = [builtin_given_names = builtin.given_names [s0]]
!41 = [builtin_given_names = builtin.given_names [s1]]
!42 = [builtin_given_names = builtin.given_names [s2]]
!43 = [builtin_given_names = builtin.given_names [r0]]
!44 = [builtin_given_names = builtin.given_names [r10]]
!45 = [builtin_given_names = builtin.given_names [r11]]
!46 = [builtin_given_names = builtin.given_names [r12]]
!47 = [builtin_given_names = builtin.given_names [s0]]
!48 = [builtin_given_names = builtin.given_names [s1]]
!49 = [builtin_given_names = builtin.given_names [r0]]
!50 = [builtin_given_names = builtin.given_names [r9]]
!51 = [builtin_given_names = builtin.given_names [r10]]
!52 = [builtin_given_names = builtin.given_names [r12]]
!53 = [builtin_given_names = builtin.given_names [r11]]
!54 = [builtin_given_names = builtin.given_names [s0]]
!55 = [builtin_given_names = builtin.given_names [s1]]
!56 = [builtin_given_names = builtin.given_names [r0]]
!57 = [builtin_given_names = builtin.given_names [r10]]
!58 = [builtin_given_names = builtin.given_names [r11]]
!59 = [builtin_given_names = builtin.given_names [r12]]
!60 = [builtin_given_names = builtin.given_names [s0]]
!61 = [builtin_given_names = builtin.given_names [s1]]
!62 = [builtin_given_names = builtin.given_names [r0]]
!63 = [builtin_given_names = builtin.given_names [r9]]
!64 = [builtin_given_names = builtin.given_names [r10]]
!65 = [builtin_given_names = builtin.given_names [r12]]
!66 = [builtin_given_names = builtin.given_names [r11]]
!67 = [builtin_given_names = builtin.given_names [s0]]
!68 = [builtin_given_names = builtin.given_names [s1]]
!69 = [builtin_given_names = builtin.given_names [r0]]
!70 = [builtin_given_names = builtin.given_names [r10]]
!71 = [builtin_given_names = builtin.given_names [r11]]
!72 = [builtin_given_names = builtin.given_names [r12]]
!73 = [builtin_given_names = builtin.given_names [s0]]
!74 = [builtin_given_names = builtin.given_names [s1]]
!75 = [builtin_given_names = builtin.given_names [r0]]
!76 = [builtin_given_names = builtin.given_names [r10]]
!77 = [builtin_given_names = builtin.given_names [r11]]
!78 = [builtin_given_names = builtin.given_names [r12]]
