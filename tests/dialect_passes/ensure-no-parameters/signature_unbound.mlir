builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier apply, mojito_symbol: builtin.string "apply", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.func <builtin.function <() -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[], <false, false>, <Thin, [], Plain, []>>, <[] {}>>) -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.func <builtin.function <() -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[], <false, false>, <Thin, [], Plain, []>>, <[] {}>>) -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"f", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r2_v0: kgen.func <builtin.function <() -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[], <false, false>, <Thin, [], Plain, []>>, <[] {}>>) !0:
        r1_v1 = kgen.call_indirect (r2_v0) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <() -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)>, <[], <false, false>, <Thin, [], Plain, []>>, <[] {}>>) -> (kgen.param <Binder<<"first", 0, "T"> ["AnyType"]; ; >>)> !1;
        hlcf.return r1_v1
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[fused<mojito.span <754, 757, Absent>>["instances.mojo": line: 0, column: 0], fused<mojito.span <754, 757, Absent>>["instances.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
