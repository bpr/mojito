builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": kgen.dtype_constant <int>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": kgen.dtype_constant <int>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.simd <7 : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": kgen.dtype_constant <int>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": kgen.dtype_constant <int>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !0;
        r1_v1 = kgen.param_constant () [] [value: kgen.none ]: <() -> (kgen.none )> !1;
        r2_v2 = kgen.param_constant () [] [value: kgen.dtype_constant <float8_e4m3fn>]: <() -> (kgen.dtype )> !2;
        r3_v3 = kgen.param_constant () [] [value: kgen.deferred <"#pop.fmf<fast>">]: <() -> (kgen.deferred )> !3;
        r4_v4 = kgen.param_constant () [] [value: kgen.target <triple = "x86_64-unknown-linux-gnu", stdlib_plugin = "default", arch = "x86-64", features = "+avx,-sse4a", data_layout = "e-m:e-i64:64", index_bit_width = 64, simd_bit_width = 256>]: <() -> (kgen.target )> !4;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
