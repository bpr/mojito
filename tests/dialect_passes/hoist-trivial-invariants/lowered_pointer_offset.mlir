builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier guarded_read, mojito_symbol: builtin.string "guarded_read", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Bool" []>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Bool" []>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"p", PosOrKw, NotVararg, Absent>, <"i", PosOrKw, NotVararg, Absent>, <"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>, r1_v1: kgen.simd <Known(1), Known(int)>, r2_v2: lit.struct <"Bool" []>) !0:
        r5_v3 = kgen.param_constant () [] [value: kgen.simd <0 : lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>>]: <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !1;
        r6_v4 = hlcf.if (r2_v2) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>
        {
          ^block3v1():
            r3_v5 = pop.offset (r0_v0, r1_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !2;
            r4_v6 = pop.load (r3_v5) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !3;
            hlcf.yield (r4_v6) [] []: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r5_v3) [] []: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> ()>
        } !4;
        hlcf.return r6_v4
    }
}

outlined_attributes:
!0 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r0, r1, r2]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
