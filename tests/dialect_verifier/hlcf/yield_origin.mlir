builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>, lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Bool" []>, lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>, lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"Bool" []>, r1_v1: lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>, r2_v2: lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>) !0:
        r3_v3 = hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>)>
        {
          ^block3v1():
            hlcf.yield (r1_v1) [] []: <(lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r2_v2) [] []: <(lit.struct <"Pointer" [Val(kgen.simd <false : lit.struct <"Bool" []>>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(lit.struct <["_value": lit.struct <["_mlir_value": mojito.integer <0: index>]> : lit.struct <"SIMDLength" []>]> : lit.struct <"AddressSpace" []>)]>) -> ()>
        } !1;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0, r1, r2]]
!1 = [builtin_given_names = builtin.given_names [r3]]
