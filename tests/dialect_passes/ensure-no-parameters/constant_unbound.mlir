builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier two, mojito_symbol: builtin.string "two", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r2_v0 = kgen.param_constant () [] [value: kgen.param_decl_ref <"two", 0, "n"> : lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>]: <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !0;
        hlcf.return r2_v0
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <688, 689, Absent>>["instances.mojo": line: 0, column: 0], fused<mojito.span <688, 689, Absent>>["instances.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
