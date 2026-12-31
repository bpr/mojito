builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(float32)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled, Unspelled, Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>, <"x3", PosOrKw, NotVararg, Absent>, <"x4", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(float32)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, r1_v1: kgen.simd <Known(4), Known(float32)>, r2_v2: kgen.simd <Known(4), Known(bool)>, r3_v3: kgen.simd <Known(1), Known(int)>, r4_v4: kgen.simd <Known(1), Known(float32)>) !0:
        r5_v5 = pop.simd_splat (r4_v4) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !1;
        r6_v6 = pop.cast (r1_v1) [] []: <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(int32)>)> !2;
        r7_v7 = pop.cast (r1_v1) [] [fastmathFlags: mojito.param <kgen.deferred  | Constant(MlirAttr("#pop.fmf<contract>"))>]: <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float64)>)> !3;
        r8_v8 = pop.bitcast (r1_v1) [] []: <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(8), Known(int16)>)> !4;
        r9_v9 = pop.simd_shuffle (r1_v1, r5_v5) [] [mask: mojito.param <pop.array <Known(4), mojito.index > | Constant(PopArray<mojito.index  [mojito.param <mojito.index  | Constant(Index(0))>, mojito.param <mojito.index  | Constant(Index(5))>, mojito.param <mojito.index  | Constant(Index(2))>, mojito.param <mojito.index  | Constant(Index(7))>]>)>]: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !5;
        r10_v10 = pop.simd_select (r2_v2, r1_v1, r5_v5) [] []: <(kgen.simd <Known(4), Known(bool)>, kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !6;
        r11_v11 = pop.simd_extractelement (r1_v1, r3_v3) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(float32)>)> !7;
        r12_v12 = pop.simd_insertelement (r1_v1, r4_v4, r3_v3) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(1), Known(float32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(float32)>)> !8;
        r13_v13 = pop.simd_reduce_and (r2_v2) [] []: <(kgen.simd <Known(4), Known(bool)>) -> (kgen.simd <Known(1), Known(bool)>)> !9;
        r14_v14 = pop.simd_reduce_or (r2_v2) [] []: <(kgen.simd <Known(4), Known(bool)>) -> (kgen.simd <Known(1), Known(bool)>)> !10;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0, r1, r2, r3, r4]]
!1 = [builtin_given_names = builtin.given_names [r5]]
!2 = [builtin_given_names = builtin.given_names [r6]]
!3 = [builtin_given_names = builtin.given_names [r7]]
!4 = [builtin_given_names = builtin.given_names [r8]]
!5 = [builtin_given_names = builtin.given_names [r9]]
!6 = [builtin_given_names = builtin.given_names [r10]]
!7 = [builtin_given_names = builtin.given_names [r11]]
!8 = [builtin_given_names = builtin.given_names [r12]]
!9 = [builtin_given_names = builtin.given_names [r13]]
!10 = [builtin_given_names = builtin.given_names [r14]]
