builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier declares, mojito_symbol: builtin.string "declares", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"i", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, mojito_slots: mojito.slots <[<"i", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(s0_v0: lit.ref <lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"x", false>]: <() -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>)> !2;
        lit.ref_store (r0_v2, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), false>]: <(lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        r1_v3 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !4;
        hlcf.return r1_v3
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[fused<mojito.span <1273, 1274, Absent>>["access.mojo": line: 63, column: 18], fused<mojito.span <1273, 1274, Some(0)>>["access.mojo": line: 63, column: 18]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <1273, 1274, Absent>>["access.mojo": line: 63, column: 18]]], []
!4 = @[fused[fused<mojito.span <1286, 1287, Absent>>["access.mojo": line: 64, column: 12], fused<mojito.span <1286, 1287, Some(1)>>["access.mojo": line: 64, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
