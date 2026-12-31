builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: pop.int_literal_bin <Add, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !0;
        r1_v1 = kgen.param_constant () [] [value: pop.int_literal_bin <Sub, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !1;
        r2_v2 = kgen.param_constant () [] [value: pop.int_literal_bin <Mul, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !2;
        r3_v3 = kgen.param_constant () [] [value: pop.int_literal_bin <FloorDiv, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !3;
        r4_v4 = kgen.param_constant () [] [value: pop.int_literal_bin <Mod, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !4;
        r5_v5 = kgen.param_constant () [] [value: pop.int_literal_bin <Lshift, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !5;
        r6_v6 = kgen.param_constant () [] [value: pop.int_literal_bin <Rshift, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !6;
        r7_v7 = kgen.param_constant () [] [value: pop.int_literal_bin <And, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !7;
        r8_v8 = kgen.param_constant () [] [value: pop.int_literal_bin <Or, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !8;
        r9_v9 = kgen.param_constant () [] [value: pop.int_literal_bin <Xor, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !9;
        r10_v10 = kgen.param_constant () [] [value: pop.int_literal_bin <Pow, kgen.param_decl_ref <"f", 1, "l"> : pop.int_literal , kgen.param_decl_ref <"f", 2, "m"> : pop.int_literal >]: <() -> (pop.int_literal )> !10;
        r11_v11 = kgen.param_constant () [] [value: kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !11;
        hlcf.return r11_v11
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
