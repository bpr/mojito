builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [], [<"__copyinit__", "S.__copyinit__">, <"__moveinit__", "S.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x0", type: builtin.type mojito.index ]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "x1", type: builtin.type mojito.index ]: <() -> ()>
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"S" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r0_v0: lit.struct <"S" []>):
        r1_v1 = kgen.variant_create (r0_v0) [] [index: builtin.integer <1: i64>, mojito_constructor: kgen.func_symbol <"S.__moveinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"S" []>) -> (kgen.variant <mojito.index , lit.struct <"S" []>>)>;
        r2_v2 = mojito.variant_copy (r1_v1) [] [index: builtin.integer <1: i64>, mojito_constructor: kgen.func_symbol <"S.__copyinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(kgen.variant <mojito.index , lit.struct <"S" []>>) -> (kgen.variant <mojito.index , lit.struct <"S" []>>)>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier S___moveinit__, mojito_symbol: builtin.string "S.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"S" []>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(r0_v3: lit.struct <"S" []>):
        hlcf.return r0_v3
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier S___copyinit__, mojito_symbol: builtin.string "S.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"S" []>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"S" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(r0_v4: lit.struct <"S" []>):
        hlcf.return r0_v4
    }
}
