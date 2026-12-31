builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block4v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block5v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, mojito_body: mojito.body <Some(8), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r6_v0: kgen.simd <Known(1), Known(int)>) !0:
        r7_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r7_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r6_v0, r7_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r8_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !2;
        r1_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]>)> !3;
        r2_v4 = mojito.literal_materialize (r1_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r0_v5 = pop.load (r7_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r3_v6 = pop.cmp (r0_v5, r2_v4) [] [pred: kgen.cmp_pred <Gt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !6;
        hlcf.if (r3_v6) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block11v1():
            r4_v7 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]> | Constant(Str("big"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>)> !7;
            r5_v8 = kgen.call (r4_v7) [] [callee: kgen.func_symbol <"Error", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)> !8;
            pop.store (r5_v8, r8_v2) [] []: <(lit.struct <"Error" []>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block12v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier loop_try, mojito_symbol: builtin.string "loop_try", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1(r32_v9: kgen.simd <Known(1), Known(int)>) !9:
        r33_v10 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !10;
        pop.stack_alloc_lifetime_start (r33_v10) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r32_v9, r33_v10) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r34_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !11;
        r0_v12 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !12;
        r1_v13 = mojito.literal_materialize (r0_v12) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r2_v14 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !14;
        r3_v15 = mojito.literal_materialize (r2_v14) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r30_v16, r31_v17 = hlcf.loop (r1_v13, r3_v15) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>
        {
          ^block14v1(r26_v18: kgen.simd <Known(1), Known(int)>, r27_v19: kgen.simd <Known(1), Known(int)>) !16:
            r5_v20 = pop.load (r33_v10) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
            r6_v21 = pop.cmp (r27_v19, r5_v20) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !18;
            hlcf.if (r6_v21) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block15v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block16v1():
                hlcf.break (r26_v18, r27_v19) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> ()>
            };
            r29_v22 = lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(34)]>]: <() -> (kgen.simd <Known(1), Known(int)>)>
            {
              ^block17v1():
                r9_v26 = pop.add (r26_v18, r27_v19) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
                pop.stack_alloc_lifetime_start (r34_v11) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                r13_v27, r12_v28 = kgen.call (r27_v19, r34_v11) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !20;
                hlcf.if (r13_v27) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block18v1():
                    lit.try_raise (r9_v26) [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <(kgen.simd <Known(1), Known(int)>) -> ()>
                }
                
                {
                  ^block19v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                lit.try_yield (r9_v26) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block20v1(v29: kgen.simd <Known(1), Known(int)>):
                lit.try_yield (v29) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block21v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block22v1(r28_v30: kgen.simd <Known(1), Known(int)>) !21:
                r35_v31 = mojito.pointer_convert (r34_v11) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !22;
                r36_v32 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !23;
                r37_v33 = kgen.call_param (r35_v31) [] [callee: kgen.get_witness <mojito.param <kgen.type  | Constant(Type(lit.struct <"Error" []>))>, "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !24;
                pop.stack_alloc_lifetime_end (r34_v11) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                r16_v34 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1000"))>)]> | Constant(IntLiteral("1000"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1000"))>)]>)> !25;
                r17_v35 = mojito.literal_materialize (r16_v34) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1000"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !26;
                r18_v36 = pop.add (r28_v30, r17_v35) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !27;
                lit.try_yield (r18_v36) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            } !28;
            r21_v23 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !29;
            r22_v24 = mojito.literal_materialize (r21_v23) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !30;
            r23_v25 = pop.add (r27_v19, r22_v24) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !31;
            hlcf.continue (r29_v22, r23_v25) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> ()>
        } !32;
        hlcf.return r30_v16
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("big"))>)]>) -> (lit.struct <"Error" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r7]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?]], [builtin_given_names = builtin.given_names [r32]]
!10 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r33]]
!11 = @[name: "e", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r34]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26, r27]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!20 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r13, r12]]
!21 = @[fused[?]], [builtin_given_names = builtin.given_names [r28]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r35]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r36]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r37]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r29]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!30 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!31 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!32 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r30, r31]]
