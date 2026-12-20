builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier nested_returns, mojito_symbol: builtin.string "nested_returns", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>, <"d", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r8_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>, r9_v1: kgen.pointer <lit.struct <"Bool" []>, Known(0)>, r10_v2: kgen.simd <Known(1), Known(int)>) !0:
        r11_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r11_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r10_v2, r11_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v4 = pop.load (r8_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !2;
        r7_v5 = hlcf.if (r0_v4) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r1_v6 = pop.load (r9_v1) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
            r4_v7 = hlcf.if (r1_v6) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
            {
              ^block4v1():
                r2_v9 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
                hlcf.return r2_v9
            }
            
            {
              ^block5v1():
                r3_v10 = pop.load (r11_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
                hlcf.yield (r3_v10) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            } !6;
            r5_v8 = pop.add (r4_v7, r4_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
            hlcf.yield (r5_v8) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block6v1():
            r6_v11 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !8;
            hlcf.yield (r6_v11) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !9;
        hlcf.return r7_v5
    }
}

outlined_attributes:
!0 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r8, r9, r10]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r11]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
