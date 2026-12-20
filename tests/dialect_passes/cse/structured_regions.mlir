builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier regions, mojito_symbol: builtin.string "regions", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>, <"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r37_v0: kgen.simd <Known(1), Known(int)>, r39_v1: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r38_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r38_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r37_v0, r38_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r1_v3 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r3_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        r34_v5 = hlcf.loop (r1_v3, r3_v4) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1(r32_v10: kgen.simd <Known(1), Known(int)>, r33_v11: kgen.simd <Known(1), Known(int)>) !4:
            r5_v12 = pop.load (r38_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            r6_v13 = pop.cmp (r33_v11, r5_v12) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !6;
            hlcf.if (r6_v13) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block5v1():
                hlcf.break (r32_v10) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>) -> ()>
            };
            r9_v14 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !7;
            r10_v15 = pop.add (r32_v10, r9_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
            r14_v16 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !9;
            r15_v17 = pop.add (r33_v11, r14_v16) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
            hlcf.continue (r10_v15, r15_v17) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> ()>
        } !11;
        r17_v6 = pop.load (r39_v1) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !12;
        r36_v7 = hlcf.if (r17_v6) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block6v1():
            r20_v18 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !13;
            r21_v19 = pop.add (r34_v5, r20_v18) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
            hlcf.yield (r21_v19) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block7v1():
            r25_v20 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !15;
            r26_v21 = pop.add (r34_v5, r25_v20) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
            hlcf.yield (r26_v21) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !17;
        r30_v8 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !18;
        r31_v9 = pop.add (r36_v7, r30_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        hlcf.return r31_v9
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r37, r39]]
!1 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r38]]
!2 = @[fused[?, fused<mojito.span <53, 54, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <67, 68, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32, r33]]
!5 = @[fused[?, fused<mojito.span <83, 84, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[?, fused<mojito.span <79, 84, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!7 = @[fused[?, fused<mojito.span <103, 104, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!8 = @[fused[?, fused<mojito.span <94, 99, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!9 = @[fused[?, fused<mojito.span <118, 119, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!10 = @[fused[?, fused<mojito.span <105, 114, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r34]]
!12 = @[fused[?, fused<mojito.span <127, 128, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!13 = @[fused[?, fused<mojito.span <147, 148, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r20]]
!14 = @[fused[?, fused<mojito.span <138, 143, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!15 = @[fused[?, fused<mojito.span <176, 177, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r25]]
!16 = @[fused[?, fused<mojito.span <167, 172, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r26]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r36]]
!18 = @[fused[?, fused<mojito.span <197, 198, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r30]]
!19 = @[fused[?, fused<mojito.span <189, 198, Absent>>["regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r31]]
