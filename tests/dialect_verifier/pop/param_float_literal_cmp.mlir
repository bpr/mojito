builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: pop.float_literal_cmp <Eq, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !0;
        r1_v1 = kgen.param_constant () [] [value: pop.float_literal_cmp <Ne, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !1;
        r2_v2 = kgen.param_constant () [] [value: pop.float_literal_cmp <Lt, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !2;
        r3_v3 = kgen.param_constant () [] [value: pop.float_literal_cmp <Le, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !3;
        r4_v4 = kgen.param_constant () [] [value: pop.float_literal_cmp <Gt, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !4;
        r5_v5 = kgen.param_constant () [] [value: pop.float_literal_cmp <Ge, kgen.param_decl_ref <"f", 3, "x"> : pop.float_literal , kgen.param_decl_ref <"f", 4, "y"> : pop.float_literal >]: <() -> (lit.struct <"Bool" []>)> !5;
        r6_v6 = kgen.param_constant () [] [value: kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !6;
        hlcf.return r6_v6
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
