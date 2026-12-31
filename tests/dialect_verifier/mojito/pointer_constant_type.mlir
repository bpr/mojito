builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]> | Constant(Pointer<Slots[Written(kgen.simd <1 : lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>>), Empty], 1>)>]: <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !0;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
