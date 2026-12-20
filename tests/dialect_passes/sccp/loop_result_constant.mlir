builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier loop_result_constant, mojito_symbol: builtin.string "loop_result_constant", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r5_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r3_v1 = hlcf.loop () [] []: <() -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r0_v3 = pop.load (r5_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !1;
            hlcf.if (r0_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                r1_v5 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
                hlcf.break (r1_v5) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r2_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
            hlcf.break (r2_v4) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !4;
        r4_v2 = pop.add (r3_v1, r3_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        hlcf.return r4_v2
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
