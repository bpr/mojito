builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier scaled, mojito_symbol: builtin.string "scaled", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r25_v0 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !0;
        r0_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !1;
        r1_v2 = mojito.literal_materialize (r0_v1) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r2_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !3;
        r3_v4 = mojito.literal_materialize (r2_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r4_v5 = pop.add (r1_v2, r3_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r5_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>)> !6;
        r6_v7 = mojito.literal_materialize (r5_v6) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r7_v8 = pop.mul (r4_v5, r6_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        pop.stack_alloc_lifetime_start (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v8, r25_v0) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r8_v9 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !9;
        r9_v10 = mojito.literal_materialize (r8_v9) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !10;
        r10_v11 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !11;
        r11_v12 = mojito.literal_materialize (r10_v11) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r12_v13 = pop.cmp (r9_v10, r11_v12) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !13;
        hlcf.if (r12_v13) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block3v1():
            r15_v15 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !14;
            r16_v16 = mojito.literal_materialize (r15_v15) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !15;
            r14_v17 = pop.load (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
            pop.stack_alloc_lifetime_end (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            r17_v18 = pop.sub (r14_v17, r16_v16) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
            pop.stack_alloc_lifetime_start (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            pop.store (r17_v18, r25_v0) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r13_v14 = pop.load (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !18;
        pop.stack_alloc_lifetime_end (r25_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        hlcf.return r13_v14
    }
}

outlined_attributes:
!0 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r25]]
!1 = @[fused[?, fused<mojito.span <38, 39, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <38, 39, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <47, 48, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <47, 48, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, fused<mojito.span <34, 49, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, fused<mojito.span <57, 58, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!7 = @[fused[?, fused<mojito.span <57, 58, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!8 = @[fused[?, fused<mojito.span <34, 59, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!9 = @[fused[?, fused<mojito.span <71, 72, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!10 = @[fused[?, fused<mojito.span <71, 72, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!11 = @[fused[?, fused<mojito.span <80, 81, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!12 = @[fused[?, fused<mojito.span <80, 81, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!13 = @[fused[?, fused<mojito.span <67, 82, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!14 = @[fused[?, fused<mojito.span <104, 105, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!15 = @[fused[?, fused<mojito.span <104, 105, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!16 = @[fused[?, fused<mojito.span <96, 97, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!17 = @[fused[?, fused<mojito.span <96, 106, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!18 = @[fused[?, fused<mojito.span <118, 119, Absent>>["probe.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
