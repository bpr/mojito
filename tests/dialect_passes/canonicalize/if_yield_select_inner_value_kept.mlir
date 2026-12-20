builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier computed_arm, mojito_symbol: builtin.string "computed_arm", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>, <"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r6_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>, r7_v1: kgen.simd <Known(1), Known(int)>, r9_v2: kgen.simd <Known(1), Known(int)>) !0:
        r8_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r8_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v1, r8_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r10_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r10_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r9_v2, r10_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v5 = pop.load (r6_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
        r1_v6 = pop.load (r8_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r2_v7 = pop.load (r10_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r4_v8 = hlcf.if (r0_v5) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r3_v9 = pop.add (r1_v6, r2_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
            r5_v10 = pop.mul (r3_v9, r2_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
            hlcf.yield (r5_v10) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r2_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !8;
        hlcf.return r4_v8
    }
}

outlined_attributes:
!0 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r6, r7, r9]]
!1 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!2 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
