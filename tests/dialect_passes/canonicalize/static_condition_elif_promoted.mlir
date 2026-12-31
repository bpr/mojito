builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier elif_promoted, mojito_symbol: builtin.string "elif_promoted", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r8_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r0_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> (lit.struct <"Bool" []>)> !1;
        r1_v2 = pop.load (r8_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !2;
        hlcf.if (r0_v1) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block3v1():
            r2_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(1))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !3;
            r5_v4 = kgen.call (r2_v3) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !4;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block4v1():
            r4_v5 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(3))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !5;
            r7_v6 = kgen.call (r4_v5) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !6;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block5v1():
            hlcf.if_elifcond_yield (r1_v2) [] []: <(lit.struct <"Bool" []>) -> ()>
        }
        
        {
          ^block6v1():
            r3_v7 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(2))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !7;
            r6_v8 = kgen.call (r3_v7) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !8;
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r8]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
