builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]>)> !0;
        r1_v1 = mojito.literal_materialize (r0_v0) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(1))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r3_v3 = mojito.store_to_mem (r2_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !3;
        r4_v4 = kgen.is_run_in_comptime_interpreter () [] []: <() -> (lit.struct <"Bool" []>)> !4;
        r5_v5 = kgen.source_loc () [] [inlineCount: mojito.param <mojito.index  | Constant(Index(1))>, mojito_source_sites: mojito.source_sites <[<Some("probe.mojo"), 10, 13, Unplaced>, <Some("probe.mojo"), 40, 43, Unplaced>]>, mojito_inlined_frames: builtin.integer <1: i64>]: <() -> (lit.struct <"Tuple$mono$Tindex$Tindex$Tstring" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !5;
        hlcf.return r1_v1
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
!5 = [builtin_given_names = builtin.given_names [r5]]
