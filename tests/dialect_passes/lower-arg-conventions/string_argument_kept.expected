builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier string_argument_kept, mojito_symbol: builtin.string "string_argument_kept", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"__module$std$string$String" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"s", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r2_v0: kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) !0:
        r0_v1 = pop.load (r2_v0) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)> !1;
        r1_v2 = mojito.call_method (r0_v1) [] [mojito_method_call: mojito.method_call <"byte_length", Some("__module$std$string$String.byte_length"), false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.struct <"__module$std$string$String" []>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        hlcf.return r1_v2
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[?, fused<mojito.span <1077, 1078, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <1077, 1092, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
