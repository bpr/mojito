builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <eq, [kgen.param_decl_ref <"f", 0, "v"> : kgen.simd <Known(4), Known(int32)>, kgen.param_decl_ref <"f", 1, "w"> : kgen.simd <Known(4), Known(int32)>]> : kgen.simd <Known(4), Known(bool)>]: <() -> (kgen.simd <Known(4), Known(bool)>)> !0;
        r1_v1 = kgen.param_constant () [] [value: kgen.param_expr <lt, [kgen.param_decl_ref <"f", 0, "v"> : kgen.simd <Known(4), Known(int32)>, kgen.param_decl_ref <"f", 1, "w"> : kgen.simd <Known(4), Known(int32)>]> : kgen.simd <Known(4), Known(bool)>]: <() -> (kgen.simd <Known(4), Known(bool)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: kgen.param_expr <le, [kgen.param_decl_ref <"f", 0, "v"> : kgen.simd <Known(4), Known(int32)>, kgen.param_decl_ref <"f", 1, "w"> : kgen.simd <Known(4), Known(int32)>]> : kgen.simd <Known(4), Known(bool)>]: <() -> (kgen.simd <Known(4), Known(bool)>)> !2;
        r3_v3 = kgen.param_constant () [] [value: kgen.param_expr <xor, [kgen.param_expr <eq, [kgen.param_decl_ref <"f", 0, "v"> : kgen.simd <Known(4), Known(int32)>, kgen.param_decl_ref <"f", 1, "w"> : kgen.simd <Known(4), Known(int32)>]> : kgen.simd <Known(4), Known(bool)>, mojito.param <kgen.simd <Known(4), Known(bool)> | Constant(Simd<bool [Bool(true), Bool(true), Bool(true), Bool(true)]>)>]> : kgen.simd <Known(4), Known(bool)>]: <() -> (kgen.simd <Known(4), Known(bool)>)> !3;
        r4_v4 = kgen.param_constant () [] [value: kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !4;
        hlcf.return r4_v4
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
