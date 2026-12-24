builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.trait_decl () [] [builtin_sym_name: builtin.identifier T, mojito_symbol: builtin.string "T", params: builtin.type kgen.generator <[lit.trait <"T">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"T", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Copyable"]>]: <() -> ()>
        {
          ^block3v1():
            
        }
    }
}
