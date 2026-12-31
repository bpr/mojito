builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier erased_raise, mojito_symbol: builtin.string "erased_raise", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r9_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !0:
        r10_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r10_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r9_v0, r10_v1) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r11_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !2;
        r12_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !3;
        r13_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !4;
        r14_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !5;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(12)]>]: <() -> ()>
        {
          ^block3v1():
            r0_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !6;
            r1_v7 = pop.load (r10_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !7;
            pop.stack_alloc_lifetime_start (r11_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
            pop.store (r1_v7, r11_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
            hlcf.if (r0_v6) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                pop.stack_alloc_lifetime_end (r11_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
                pop.stack_alloc_lifetime_start (r13_v4) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                r5_v8, r2_v9 = kgen.call (r1_v7, r13_v4) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !8;
                hlcf.if (r5_v8) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block5v1():
                    r6_v10 = pop.load (r13_v4) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Error" []>)> !9;
                    pop.stack_alloc_lifetime_end (r13_v4) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_start (r12_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    pop.store (r6_v10, r12_v3) [] []: <(lit.struct <"Error" []>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block6v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block7v1():
                pop.stack_alloc_lifetime_start (r14_v5) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                r7_v11, r3_v12 = kgen.call (r1_v7, r14_v5) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !10;
                hlcf.if (r7_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block8v1():
                    r8_v13 = pop.load (r14_v5) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Error" []>)> !11;
                    pop.stack_alloc_lifetime_end (r14_v5) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_start (r12_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    pop.store (r8_v13, r12_v3) [] []: <(lit.struct <"Error" []>, kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block9v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                pop.stack_alloc_lifetime_end (r11_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
                hlcf.yield () [] []: <() -> ()>
            };
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block10v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block11v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block12v1():
            r15_v14 = pop.pointer_bitcast (r12_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !12;
            r4_v15 = pop.load (r15_v14) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !13;
            r16_v16 = mojito.pointer_convert (r12_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !14;
            r17_v17 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !15;
            r18_v18 = kgen.call_param (r16_v16) [] [callee: kgen.get_witness <mojito.param <kgen.type  | Constant(Type(lit.struct <"Error" []>))>, "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !16;
            pop.stack_alloc_lifetime_end (r12_v3) [] []: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> ()>;
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <true, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Some(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1(r0_v19: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !17:
        r1_v20 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !18;
        pop.stack_alloc_lifetime_start (r1_v20) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r0_v19, r1_v20) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r2_v21 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !19;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r9]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!2 = @[name: "s", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r11]]
!3 = @[name: "e", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r12]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!8 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r5, r2]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!10 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r7, r3]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!17 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!18 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r1]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
