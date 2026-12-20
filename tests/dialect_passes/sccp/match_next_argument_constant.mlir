builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier match_next_argument_constant, mojito_symbol: builtin.string "match_next_argument_constant", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r6_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r0_v1 = pop.load (r6_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !1;
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r2_v3 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        hlcf.match () [] []: <() -> ()>
        {
          ^block3v1(r5_v4: kgen.simd <Known(1), Known(int)>) !4:
            hlcf.return r5_v4
        }
        
        {
          ^block4v1():
            hlcf.if (r0_v1) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block6v1():
                hlcf.match_next (r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            };
            hlcf.match_next (r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block7v1(r3_v5: kgen.simd <Known(1), Known(int)>) !5:
            r4_v6 = pop.add (r3_v5, r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
            hlcf.match_next (r4_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        };
        hlcf.return r1_v2
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
