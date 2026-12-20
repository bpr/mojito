builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier owned_reloaded_argument, mojito_symbol: builtin.string "owned_reloaded_argument", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(64), Known(int)>) -> (kgen.simd <Known(64), Known(int)>)>, <[OwnedInMem], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(64), Known(int)>) -> (kgen.simd <Known(64), Known(int)>)>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(64), Known(int)>) !0:
        r1_v1 = pop.add (r0_v0, r0_v0) [] []: <(kgen.simd <Known(64), Known(int)>, kgen.simd <Known(64), Known(int)>) -> (kgen.simd <Known(64), Known(int)>)> !1;
        hlcf.return r1_v1
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <920, 921, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[fused<mojito.span <938, 943, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <938, 943, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
