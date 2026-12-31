builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, r1_v1: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, r2_v2: kgen.simd <Known(1), Known(int)>) !0:
        r3_v3 = pop.atomic_rmw (r1_v1, r2_v2) [] [bin_op: pop.bin_op <Add>, ordering: pop.atomic_ordering <Monotonic>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        r4_v4 = pop.atomic_rmw (r1_v1, r2_v2) [] [bin_op: pop.bin_op <Add>, ordering: pop.atomic_ordering <Unordered>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r5_v5 = pop.atomic_cmpxchg (r1_v1, r2_v2, r2_v2) [] [success_ordering: pop.atomic_ordering <SeqCst>, failure_ordering: pop.atomic_ordering <Acquire>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(bool)>)>)> !3;
        r6_v6 = pop.atomic_cmpxchg (r1_v1, r2_v2, r2_v2) [] [success_ordering: pop.atomic_ordering <SeqCst>, failure_ordering: pop.atomic_ordering <Release>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(bool)>)>)> !4;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0, r1, r2]]
!1 = [builtin_given_names = builtin.given_names [r3]]
!2 = [builtin_given_names = builtin.given_names [r4]]
!3 = [builtin_given_names = builtin.given_names [r5]]
!4 = [builtin_given_names = builtin.given_names [r6]]
