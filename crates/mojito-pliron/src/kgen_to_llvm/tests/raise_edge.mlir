builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"probe", [], [<"__deinit__", "Error.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "x0", type: builtin.type mojito.index ]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "x1", type: builtin.type mojito.index ]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "x2", type: builtin.type mojito.index ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StopIteration, mojito_symbol: builtin.string "StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"probe", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(r0_v0: mojito.index ):
        r2_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StopIteration" []>, Known(0)>)>;
        r3_v2, r1_v3 = kgen.call (r0_v0, r2_v1) [] [callee: kgen.func_symbol <"g", [] : kgen.generator <[], kgen.func <builtin.function <(mojito.index , lit.struct <"StopIteration" []>) -> (mojito.index )>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(mojito.index , kgen.pointer <lit.struct <"StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, mojito.index )>;
        hlcf.if (r3_v2) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block6v1():
            hlcf.return r0_v0
        }
        
        {
          ^block7v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return r1_v3
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier g, mojito_symbol: builtin.string "g", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <true, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , lit.struct <"StopIteration" []>) -> (mojito.index )>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Some(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block8v1(r0_v4: mojito.index ):
        r1_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StopIteration" []>, Known(0)>)>;
        hlcf.return r0_v4
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier Error___deinit__, mojito_symbol: builtin.string "Error.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(r0_v6: lit.struct <"Error" []>):
        hlcf.return 
    }
}
