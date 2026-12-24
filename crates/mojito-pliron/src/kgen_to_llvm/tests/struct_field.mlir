builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"probe", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x0", type: builtin.type mojito.index ]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "x1", type: builtin.type mojito.index ]: <() -> ()>
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r0_v0: mojito.index , r1_v1: mojito.index ):
        r2_v2 = kgen.struct_create (r0_v0, r1_v1) [] []: <(mojito.index , mojito.index ) -> (lit.struct <"S" []>)>;
        r3_v3 = mojito.field_get (r2_v2) [] [field: builtin.string "x1"]: <(lit.struct <"S" []>) -> (mojito.index )>;
        hlcf.return r3_v3
    }
}
