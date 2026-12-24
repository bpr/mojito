builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier T, mojito_symbol: builtin.string "T", params: builtin.type kgen.generator <[lit.trait <"T">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"T", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Copyable"]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_get, mojito_symbol: builtin.string "__trait_dispatch.get", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Bool" []>) -> (kgen.param <SelfType>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"Bool" []>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "get", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>, v1: lit.struct <"Bool" []>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    }
}
