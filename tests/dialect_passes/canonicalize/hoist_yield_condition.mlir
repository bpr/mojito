builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier yields_condition, mojito_symbol: builtin.string "yields_condition", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r4_v0: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r0_v1 = pop.load (r4_v0) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !1;
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !2;
        r2_v3 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> (lit.struct <"Bool" []>)> !3;
        r3_v4 = hlcf.if (r0_v1) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)>
        {
          ^block3v1():
            hlcf.yield (r1_v2) [] []: <(lit.struct <"Bool" []>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r2_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
        } !4;
        hlcf.return r3_v4
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
