builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier guarded, mojito_symbol: builtin.string "guarded", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>, <[Unspelled, Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"guarded", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r11_v0: kgen.pointer <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>, r12_v1: kgen.simd <Known(1), Known(int)>) !0:
        r13_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r13_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r12_v1, r13_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r14_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !2;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(14)]>]: <() -> ()>
        {
          ^block3v1():
            r0_v7 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("42"))>)]> | Constant(IntLiteral("42"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("42"))>)]>)> !3;
            r2_v8 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !4;
            r3_v9 = mojito.literal_materialize (r2_v8) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            r1_v10 = pop.load (r13_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
            r4_v11 = pop.cmp (r1_v10, r3_v9) [] [pred: kgen.cmp_pred <Gt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !7;
            hlcf.if (r4_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                r5_v12 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]> | Constant(Str("big"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>)> !8;
                r6_v13 = kgen.call (r5_v12) [] [callee: kgen.func_symbol <"Error", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)> !9;
                pop.stack_alloc_lifetime_start (r14_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                pop.store (r6_v13, r14_v3) [] []: <(lit.struct <"Error" []>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block6v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block7v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block8v1():
            r7_v14 = pop.load (r14_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Error" []>)> !10;
            r15_v15 = mojito.pointer_convert (r14_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !11;
            r16_v16 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !12;
            r17_v17 = kgen.call_param (r15_v15) [] [callee: kgen.get_witness <mojito.param <kgen.type  | Constant(Type(lit.struct <"Error" []>))>, "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !13;
            pop.stack_alloc_lifetime_end (r14_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
            r8_v18 = kgen.call (r7_v14) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Error" []>) -> (kgen.none )> !14;
            lit.try_yield () [] []: <() -> ()>
        };
        r18_v4 = mojito.pointer_convert (r11_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !15;
        r19_v5 = pop.load (r18_v4) [] []: <(lit.ref <kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !16;
        r9_v6 = mojito.value_copy (r19_v5) [] []: <(kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>) -> (kgen.param <Binder<<"guarded", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !17;
        hlcf.return r9_v6
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11, r12]]
!1 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r13]]
!2 = @[name: "e", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r14]]
!3 = @[fused[?, fused<mojito.span <523, 525, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, fused<mojito.span <541, 542, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, fused<mojito.span <541, 542, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, fused<mojito.span <537, 538, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, fused<mojito.span <537, 542, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, fused<mojito.span <568, 573, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, fused<mojito.span <562, 574, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!10 = @[fused[?, fused<mojito.span <603, 604, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!14 = @[fused[?, fused<mojito.span <597, 605, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!17 = @[fused[?, fused<mojito.span <617, 618, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
