builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"probe", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x0", type: builtin.type mojito.index ]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "x1", type: builtin.type mojito.index ]: <() -> ()>
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, lit.struct <"S" []>, lit.struct <"S" []>) -> (lit.struct <"S" []>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"S" []>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r0_v0: builtin.integer i1, r1_v1: lit.struct <"S" []>, r2_v2: lit.struct <"S" []>):
        r3_v3 = hlcf.if (r0_v0) [] []: <(builtin.integer i1) -> (lit.struct <"S" []>)>
        {
          ^block4v1():
            hlcf.yield (r1_v1) [] []: <(lit.struct <"S" []>) -> ()>
        }
        
        {
          ^block5v1():
            hlcf.yield (r2_v2) [] []: <(lit.struct <"S" []>) -> ()>
        };
        hlcf.return r3_v3
    }
}
