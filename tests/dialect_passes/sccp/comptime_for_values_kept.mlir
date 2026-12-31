builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier comptime_for_values_kept, mojito_symbol: builtin.string "comptime_for_values_kept", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"count", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r18_v0 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !0;
        r0_v1 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r15_v2 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        pop.stack_alloc_lifetime_start (r18_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r0_v1, r18_v0) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r9_v3 = hlcf.comptime_for (r0_v1) [] [initial: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$comptime$count$0" []>)>, kgen.param_decl_ref <"count", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>, hasNext: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_has_next" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"Bool" []>, getNextIter: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_iter" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>, paramDecl: kgen.param_decl <<"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>>, mojito_next_value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1(r8_v6: kgen.simd <Known(1), Known(int)>) !3:
            hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_has_next" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"Bool" []>]]: <() -> ()>
            {
              ^block4v1():
                r1_v7 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
                r16_v8 = kgen.param_constant () [] [value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !5;
                r2_v9 = mojito.field_get (r16_v8) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !6;
                r3_v10 = pop.cmp (r2_v9, r1_v7) [] [pred: kgen.cmp_pred <Eq>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !7;
                hlcf.if (r3_v10) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block5v1():
                    hlcf.comptime_for_break (r8_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
                }
                
                {
                  ^block6v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                r4_v11 = pop.load (r18_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
                r17_v12 = kgen.param_constant () [] [value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !9;
                r5_v13 = mojito.field_get (r17_v12) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !10;
                r6_v14 = pop.add (r4_v11, r5_v13) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
                pop.stack_alloc_lifetime_start (r18_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
                pop.store (r6_v14, r18_v0) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
                r10_v15 = pop.add (r8_v6, r1_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
                r11_v16 = pop.cmp (r8_v6, r1_v7) [] [pred: kgen.cmp_pred <Eq>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !13;
                hlcf.if (r11_v16) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block7v1():
                    r12_v17 = pop.add (r1_v7, r1_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
                    hlcf.yield () [] []: <() -> ()>
                }
                
                {
                  ^block8v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                hlcf.comptime_for_continue (r10_v15) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block9v1():
                hlcf.comptime_for_break (r8_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            };
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block10v1():
            hlcf.unreachable () [] []: <() -> ()>
        } !15;
        r7_v4 = pop.load (r18_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        r13_v5 = pop.cmp (r9_v3, r15_v2) [] [pred: kgen.cmp_pred <Eq>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !17;
        hlcf.if (r13_v5) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block11v1():
            r14_v18 = pop.add (r15_v2, r15_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !18;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block12v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return r9_v3
    }
}

outlined_attributes:
!0 = @[name: "total", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r18]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r8]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
