builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier same, mojito_symbol: builtin.string "same", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"f", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r38_v0: kgen.simd <Known(1), Known(int)>, r40_v1: kgen.simd <Known(1), Known(float64)>) !0:
        r39_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r39_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r38_v0, r39_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r41_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(float64)>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r41_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(float64)>, Known(0)>) -> ()>;
        pop.store (r40_v1, r41_v3) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.pointer <kgen.simd <Known(1), Known(float64)>, Known(0)>) -> ()>;
        r29_v4 = pop.load (r39_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r30_v5 = pop.load (r41_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(float64)>, Known(0)>) -> (kgen.simd <Known(1), Known(float64)>)> !4;
        r1_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !5;
        r2_v7 = mojito.literal_materialize (r1_v6) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        r5_v8 = pop.cmp (r29_v4, r29_v4) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !7;
        r31_v9 = hlcf.if (r5_v8) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r7_v14 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !8;
            r8_v15 = mojito.literal_materialize (r7_v14) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
            r9_v16 = pop.add (r2_v7, r8_v15) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
            hlcf.yield (r9_v16) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r2_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !11;
        r13_v10 = pop.cmp (r29_v4, r29_v4) [] [pred: kgen.cmp_pred <Ge>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !12;
        r32_v11 = hlcf.if (r13_v10) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block5v1():
            r15_v17 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !13;
            r16_v18 = mojito.literal_materialize (r15_v17) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !14;
            r17_v19 = pop.add (r31_v9, r16_v18) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !15;
            hlcf.yield (r17_v19) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block6v1():
            hlcf.yield (r31_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !16;
        r22_v12 = pop.cmp (r30_v5, r30_v5) [] [pred: kgen.cmp_pred <Eq>]: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (lit.struct <"Bool" []>)> !17;
        r33_v13 = hlcf.if (r22_v12) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block7v1():
            r24_v20 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>)> !18;
            r25_v21 = mojito.literal_materialize (r24_v20) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !19;
            r26_v22 = pop.add (r32_v11, r25_v21) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !20;
            hlcf.yield (r26_v22) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block8v1():
            hlcf.yield (r32_v11) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !21;
        hlcf.return r33_v13
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r38, r40]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r39]]
!2 = @[name: "f", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r41]]
!3 = @[fused[?, fused<mojito.span <49, 50, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r29]]
!4 = @[fused[?, fused<mojito.span <136, 137, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r30]]
!5 = @[fused[?, fused<mojito.span <63, 64, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[fused[?, fused<mojito.span <63, 64, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, fused<mojito.span <72, 77, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!8 = @[fused[?, fused<mojito.span <92, 93, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!9 = @[fused[?, fused<mojito.span <92, 93, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!10 = @[fused[?, fused<mojito.span <87, 88, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!12 = @[fused[?, fused<mojito.span <101, 107, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!13 = @[fused[?, fused<mojito.span <122, 123, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!14 = @[fused[?, fused<mojito.span <122, 123, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!15 = @[fused[?, fused<mojito.span <117, 118, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!17 = @[fused[?, fused<mojito.span <145, 151, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r22]]
!18 = @[fused[?, fused<mojito.span <166, 167, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r24]]
!19 = @[fused[?, fused<mojito.span <166, 167, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r25]]
!20 = @[fused[?, fused<mojito.span <161, 162, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r26]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
