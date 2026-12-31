builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier rebound, mojito_symbol: builtin.string "rebound", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !0;
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r10_v3 = mojito.loans_establish (s1_v1, s0_v0, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !3;
        r11_v4 = mojito.interiors_invalidate (s0_v0) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !4;
        r12_v5 = mojito.loans_establish (s1_v1, s0_v0, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !5;
        r13_v6 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !6;
        hlcf.return r0_v2
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier rebound_in_the_mutating_arm, mojito_symbol: builtin.string "rebound_in_the_mutating_arm", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        s0_v7 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !7;
        s1_v8 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !8;
        r0_v9 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !9;
        r9_v10 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !10;
        r10_v11 = mojito.loans_establish (s1_v8, s0_v7, s0_v7) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !11;
        hlcf.if (r9_v10) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block4v1():
            r11_v13 = mojito.interiors_invalidate (s0_v7) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !12;
            r12_v14 = mojito.loans_establish (s1_v8, s0_v7, s0_v7) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !13;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block5v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r13_v12 = lit.ref_load (s1_v8) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !14;
        hlcf.return r0_v9
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier reference_consumed_then_stored, mojito_symbol: builtin.string "reference_consumed_then_stored", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1():
        s0_v15 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !15;
        s1_v16 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !16;
        r0_v17 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !17;
        r10_v18 = mojito.loans_establish (s1_v16, s0_v15, s0_v15) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Some[Interior(Known("element"))]>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !18;
        lit.ownership_mark_destroyed (s1_v16) [] []: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r11_v19 = mojito.interiors_invalidate (s0_v15) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !19;
        r12_v20 = lit.ref_load (s0_v15) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !20;
        lit.ref_store (r12_v20, s1_v16) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"S" []>), false>]: <(lit.struct <"S" []>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r13_v21 = lit.ref_load (s1_v16) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !21;
        hlcf.return r0_v17
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [r0]]
!3 = [builtin_given_names = builtin.given_names [r10]]
!4 = [builtin_given_names = builtin.given_names [r11]]
!5 = [builtin_given_names = builtin.given_names [r12]]
!6 = [builtin_given_names = builtin.given_names [r13]]
!7 = [builtin_given_names = builtin.given_names [s0]]
!8 = [builtin_given_names = builtin.given_names [s1]]
!9 = [builtin_given_names = builtin.given_names [r0]]
!10 = [builtin_given_names = builtin.given_names [r9]]
!11 = [builtin_given_names = builtin.given_names [r10]]
!12 = [builtin_given_names = builtin.given_names [r11]]
!13 = [builtin_given_names = builtin.given_names [r12]]
!14 = [builtin_given_names = builtin.given_names [r13]]
!15 = [builtin_given_names = builtin.given_names [s0]]
!16 = [builtin_given_names = builtin.given_names [s1]]
!17 = [builtin_given_names = builtin.given_names [r0]]
!18 = [builtin_given_names = builtin.given_names [r10]]
!19 = [builtin_given_names = builtin.given_names [r11]]
!20 = [builtin_given_names = builtin.given_names [r12]]
!21 = [builtin_given_names = builtin.given_names [r13]]
