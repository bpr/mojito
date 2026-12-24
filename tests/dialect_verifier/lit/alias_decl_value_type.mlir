builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"S", 0, "Element"> : lit.struct <"Bool" []>>, value: builtin.type lit.struct <"Bool" []>]: <() -> ()>
    }
}
