builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !0;
        r1_v1 = kgen.param_constant () [] [value: lit.any_origin  : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>]: <() -> (lit.origin <Known(false)>)> !2;
        r3_v3 = kgen.param_constant () [] [value: lit.origin_union [] : lit.origin <Known(false)>]: <() -> (lit.origin <Known(false)>)> !3;
        r4_v4 = kgen.param_constant () [] [value: lit.origin_union [mojito.local_origin <3> : lit.origin <Known(true)>, mojito.local_origin <4> : lit.origin <Known(true)>] : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !4;
        r5_v5 = kgen.param_constant () [] [value: lit.origin_set [mojito.local_origin <4> : lit.origin <Known(false)>, mojito.local_origin <3> : lit.origin <Known(true)>] : lit.origin_set ]: <() -> (lit.origin_set )> !5;
        r6_v6 = kgen.param_constant () [] [value: lit.origin_mutcast <mojito.local_origin <3> : lit.origin <Known(true)>> : lit.origin <Known(false)>]: <() -> (lit.origin <Known(false)>)> !6;
        r7_v7 = kgen.param_constant () [] [value: lit.origin_field <mojito.local_origin <3> : lit.origin <Known(true)>, "x"> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !7;
        r8_v8 = kgen.param_constant () [] [value: lit.origin_element <mojito.local_origin <3> : lit.origin <Known(true)>, Known(1)> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !8;
        r9_v9 = kgen.param_constant () [] [value: lit.origin_element <mojito.local_origin <3> : lit.origin <Known(true)>, Expr(kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !9;
        r10_v10 = kgen.param_constant () [] [value: lit.interior_origin <mojito.local_origin <3> : lit.origin <Known(true)>, Known("element")> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !10;
        r11_v11 = kgen.param_constant () [] [value: lit.origin_subtree <mojito.local_origin <3> : lit.origin <Known(true)>> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !11;
        r12_v12 = kgen.param_constant () [] [value: lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>]: <() -> (lit.origin <Known(true)>)> !12;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
!5 = [builtin_given_names = builtin.given_names [r5]]
!6 = [builtin_given_names = builtin.given_names [r6]]
!7 = [builtin_given_names = builtin.given_names [r7]]
!8 = [builtin_given_names = builtin.given_names [r8]]
!9 = [builtin_given_names = builtin.given_names [r9]]
!10 = [builtin_given_names = builtin.given_names [r10]]
!11 = [builtin_given_names = builtin.given_names [r11]]
!12 = [builtin_given_names = builtin.given_names [r12]]
