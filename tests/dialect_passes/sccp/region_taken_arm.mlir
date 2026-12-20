builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier taken_arm, mojito_symbol: builtin.string "taken_arm", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r8_v0: kgen.simd <Known(1), Known(int)>) !0:
        r9_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r9_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r8_v0, r9_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r1_v3 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        r2_v4 = pop.cmp (r0_v2, r1_v3) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !4;
        r5_v5 = hlcf.if (r2_v4) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r3_v7 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !5;
            hlcf.yield (r3_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block4v1():
            r4_v8 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(8))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !6;
            r7_v9 = pop.add (r4_v8, r4_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
            hlcf.yield (r7_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !8;
        r6_v6 = pop.add (r5_v5, r5_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        hlcf.return r6_v6
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r8]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r9]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
