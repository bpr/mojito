builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier constant_argument, mojito_symbol: builtin.string "constant_argument", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r7_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r1_v1 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r6_v2 = hlcf.loop (r1_v1) [] []: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1(r2_v3: kgen.simd <Known(1), Known(int)>) !2:
            r0_v4 = pop.load (r7_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
            r3_v5 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
            r4_v6 = pop.add (r2_v3, r3_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            r5_v7 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !6;
            hlcf.if (r0_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                hlcf.continue (r5_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.break (r4_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !7;
        hlcf.return r6_v2
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
