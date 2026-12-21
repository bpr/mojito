builtin.module @main
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier M, mojito_symbol: builtin.string "M", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"M" []>, lit.struct <"M" []>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"M" []>, Known(0)>, kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block3v1(r3_v0: kgen.pointer <lit.struct <"M" []>, Known(0)>, r4_v1: kgen.pointer <lit.struct <"M" []>, Known(0)>) !0:
        r5_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !1;
        r0_v3 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(3))>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !2;
        pop.stack_alloc_lifetime_start (r5_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()> !3;
        pop.store (r0_v3, r5_v2) [] []: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()> !4;
        r6_v4 = kgen.struct_gep (r5_v2) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !5;
        r1_v5 = pop.load (r6_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        r2_v6 = pop.load (r3_v0) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (lit.struct <"M" []>)> !7;
        hlcf.return r0_v3
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3, r4]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?]], []
!4 = @[fused[?]], []
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
