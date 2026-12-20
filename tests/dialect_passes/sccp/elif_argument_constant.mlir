builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier elif_argument_constant, mojito_symbol: builtin.string "elif_argument_constant", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r10_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r0_v1 = pop.load (r10_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !1;
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r7_v3 = hlcf.if (r0_v1) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            hlcf.yield (r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block4v1(r6_v4: kgen.simd <Known(1), Known(int)>) !3:
            r9_v5 = pop.add (r6_v4, r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
            hlcf.yield (r9_v5) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block5v1():
            r2_v6 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !5;
            r3_v7 = pop.add (r1_v2, r2_v6) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
            r4_v8 = pop.cmp (r3_v7, r2_v6) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !7;
            hlcf.if_elifcond_yield (r4_v8, r3_v7) [] []: <(lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block6v1(r5_v9: kgen.simd <Known(1), Known(int)>) !8:
            r8_v10 = pop.add (r5_v9, r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
            hlcf.yield (r8_v10) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !10;
        hlcf.return r7_v3
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r10]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
