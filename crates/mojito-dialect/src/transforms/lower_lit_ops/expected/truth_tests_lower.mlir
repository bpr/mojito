builtin.module @main
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(5))>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !0;
        r8_v1 = mojito.field_get (r0_v0) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        r6_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r7_v3 = pop.cmp (r8_v1, r6_v2) [] [pred: kgen.cmp_pred <Ne>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(bool)>)> !3;
        r1_v4 = kgen.struct_create (r7_v3) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)> !4;
        r2_v5 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !5;
        r3_v6 = mojito.value_copy (r2_v5) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !6;
        r4_v7 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !7;
        r5_v8 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !8;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
