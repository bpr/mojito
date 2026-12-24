builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable"]: <() -> ()>
        {
          ^block4v1():
            v9 = kgen.param_constant () [] [value: kgen.param_expr <mojito.index  | Constant(Index(0))>]: <() -> (mojito.index )>
        }
    }
}
